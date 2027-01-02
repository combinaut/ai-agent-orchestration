use super::{Error, Event, Folder, Log, MAX_PAGES, WRITER_WAIT, clock, mailbox};
use std::{
    sync::{Arc, mpsc},
    thread,
};

impl Log {
    pub(in crate::external::remote) fn clear_pending(folder: &Folder) -> std::io::Result<bool> {
        if folder.identity("log.db")?.is_none() && !folder.path("uploads").exists() {
            return Ok(false);
        }
        Ok(Self::new(folder.clone(), MAX_PAGES)
            .cancel_all()
            .unwrap_or_else(|error| {
                eprintln!("orch: could not clear pending phone messages and files: {error}");
                false
            }))
    }

    pub(in crate::external::remote) fn cancel_all(&self) -> std::result::Result<bool, Error> {
        self.mailbox(|db| {
            mailbox::cancel(db, None, true)?;
            db.execute("UPDATE uploads SET expires=0 WHERE position IS NULL", [])?;
            Ok(())
        })?;
        self.sweep(clock::seconds(), true)?;
        self.mailbox(|db| {
            db.query_row("SELECT EXISTS(SELECT 1 FROM uploads)", [], |row| row.get(0))
        })
    }

    /// Waits for a short time only, so a stuck log cannot keep the server running.
    pub(in crate::external::remote) fn write_stopped(self: Arc<Self>) {
        let (done, written) = mpsc::channel();
        thread::spawn(move || {
            let _ = self.write(Event::Stopped);
            let _ = done.send(());
        });
        let _ = written.recv_timeout(WRITER_WAIT);
    }
}

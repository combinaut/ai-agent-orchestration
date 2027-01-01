use super::{Duration, Instant, Key, Ui, io};
fn listen(ui: &mut Ui, pending: &mut Option<Key>) -> io::Result<()> {
    match ui.key()? {
        Some(Key::Char('q')) => return Err(io::ErrorKind::Interrupted.into()),
        Some(key @ (Key::Char(' ' | 'a' | 'b' | 'x' | 'r') | Key::Up | Key::Down))
            if pending.is_none() =>
        {
            *pending = Some(key);
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn work<T: Send + 'static>(
    ui: &mut Ui,
    pending: &mut Option<Key>,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    use std::sync::atomic::Ordering;
    let stop = ui.stop.clone();
    let inherit = crate::external::setup::service_home::inherit();
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        inherit();
        super::super::process::cancel_on(Some(stop));
        let _ = send.send(task());
    })?;
    loop {
        match receive.try_recv() {
            Ok(result) => return Ok(result),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other("Remote check failed."));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        if let Err(error) = listen(ui, pending) {
            ui.stop.store(true, Ordering::Relaxed);
            let _ = receive.recv_timeout(Duration::from_millis(50));
            return Err(error);
        }
    }
}

pub(in crate::external::remote::guide) fn check<T: Send + 'static>(
    ui: &mut Ui,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    if !ui.popup {
        return Ok(task());
    }
    work(ui, &mut None, task)
}

pub(super) fn until(ui: &mut Ui, pending: &mut Option<Key>, next: Instant) -> io::Result<()> {
    while Instant::now() < next {
        listen(ui, pending)?;
    }
    Ok(())
}

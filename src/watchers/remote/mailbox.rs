use std::{sync::mpsc, thread, time::Duration};

pub(crate) fn start(
    mut tick: impl FnMut() + Send + 'static,
) -> std::io::Result<mpsc::SyncSender<()>> {
    let (stop, rx) = mpsc::sync_channel(0);
    thread::Builder::new()
        .name("remote-mailbox".into())
        .spawn(move || {
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(500))
            {
                tick();
            }
        })?;
    Ok(stop)
}

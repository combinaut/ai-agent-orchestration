use std::io;
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc,
};

/// Gives one message when the server has to stop.
pub(super) fn requests() -> io::Result<mpsc::Receiver<()>> {
    let (send, requests) = mpsc::channel(1);
    let hangup = SignalKind::hangup();
    for kind in [SignalKind::terminate(), SignalKind::interrupt(), hangup] {
        let mut signal = signal(kind)?;
        let send = send.clone();
        tokio::spawn(async move {
            signal.recv().await;
            let _ = send.send(()).await;
        });
    }
    Ok(requests)
}

use super::{Duration, Instant, Key, Ui, io};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

const CHANGE_LIMIT: Duration = Duration::from_secs(60);

fn listen(ui: &mut Ui, pending: &mut Option<Key>, pairing: bool) -> io::Result<()> {
    match ui.read_key()? {
        Some(Key::Esc) if pairing => *pending = Some(Key::Esc),
        Some(Key::Esc | Key::Char('q')) => return Err(io::ErrorKind::Interrupted.into()),
        Some(key @ (Key::Char('s' | 'a' | 'b' | 'x' | 'r') | Key::Up | Key::Down))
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
    pairing: bool,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let receive = spawn(ui.stop.clone(), task)?;
    loop {
        match receive.try_recv() {
            Ok(result) => return Ok(result),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other("Remote check failed."));
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if let Err(error) = listen(ui, pending, pairing) {
            ui.stop.store(true, Ordering::Relaxed);
            let _ = receive.recv_timeout(Duration::from_millis(50));
            return Err(error);
        }
    }
}

fn spawn<T: Send + 'static>(
    stop: Arc<AtomicBool>,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<mpsc::Receiver<T>> {
    let inherit = crate::external::setup::service_home::inherit();
    let (send, receive) = mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        inherit();
        super::super::process::cancel_on(Some(stop));
        let _ = send.send(task());
    })?;
    Ok(receive)
}

pub(super) fn change<T: Send + 'static>(
    ui: &mut Ui,
    pending: &mut Option<Key>,
    message: &str,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let deadline = Instant::now() + CHANGE_LIMIT;
    let receive = spawn(Arc::default(), task)?;
    let mut display = ui.message(message, "", "");
    while display.is_ok() && Instant::now() < deadline {
        match receive.try_recv() {
            Ok(result) => return Ok(result),
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => display = listen(ui, pending, false),
        }
    }
    let result = receive
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => {
                io::Error::new(io::ErrorKind::TimedOut, "Remote change timed out.")
            }
            mpsc::RecvTimeoutError::Disconnected => io::Error::other("Remote change failed."),
        })?;
    display?;
    Ok(result)
}

pub(in crate::external::remote::guide) fn check<T: Send + 'static>(
    ui: &mut Ui,
    task: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    if !ui.popup {
        return Ok(task());
    }
    work(ui, &mut None, false, task)
}

pub(super) fn until(
    ui: &mut Ui,
    pending: &mut Option<Key>,
    next: Instant,
    pairing: bool,
) -> io::Result<()> {
    while Instant::now() < next {
        listen(ui, pending, pairing)?;
    }
    Ok(())
}

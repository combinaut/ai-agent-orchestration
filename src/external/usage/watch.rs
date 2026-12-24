use super::collect;
use crate::{external::settings, paths::Paths};
use signal_hook::{
    consts::{SIGINT, SIGTERM},
    flag,
};
use std::{
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) fn enabled() -> bool {
    match settings::resolved() {
        Ok(v) => v["ORCH_HERDR_USAGE_AUTO_REFRESH"] != "0",
        Err(e) => {
            eprintln!("Skipping automatic usage collection: {e}");
            false
        }
    }
}

fn pass(signal: &AtomicUsize) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(30);
    if !enabled() {
        return Ok(());
    }
    let paths = Paths::for_settings().map_err(io::Error::other)?;
    refresh(&paths, signal, deadline)
}

fn refresh(paths: &Paths, signal: &AtomicUsize, deadline: Instant) -> io::Result<()> {
    let stop = || signal.load(Ordering::Relaxed) != 0 || Instant::now() >= deadline;
    collect::refresh(&paths.claude, &stop, false, None)?;
    if stop() && signal.load(Ordering::Relaxed) == 0 {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "usage refresh deadline exceeded",
        ));
    }
    Ok(())
}

pub(crate) fn watch(repeat: bool, interval: Duration, dir: Option<&Path>) -> io::Result<u8> {
    let signal = Arc::new(AtomicUsize::new(0));
    let term = flag::register_usize(SIGTERM, signal.clone(), 143)?;
    let interrupt = flag::register_usize(SIGINT, signal.clone(), 130)?;
    let result = run(repeat, interval, &signal, dir);
    signal_hook::low_level::unregister(term);
    signal_hook::low_level::unregister(interrupt);
    result
}

fn record(dir: &Path, ok: bool) -> io::Result<()> {
    use crate::{external::watch::Store, watchers::Mode};
    let mut db = Store::open(dir).map_err(io::Error::other)?;
    db.outcome(Mode::Usage, ok, jiff::Timestamp::now().as_second())
        .map_err(io::Error::other)
}

fn run(
    repeat: bool,
    interval: Duration,
    signal: &AtomicUsize,
    dir: Option<&Path>,
) -> io::Result<u8> {
    loop {
        let result = pass(signal);
        if let Some(dir) = dir
            && signal.load(Ordering::Relaxed) == 0
        {
            record(dir, result.is_ok())?;
        }
        if !repeat {
            result?;
            break;
        }
        if let Err(error) = result {
            eprintln!("usage: {error}");
        }
        pause(interval, signal);
        if signal.load(Ordering::Relaxed) != 0 {
            break;
        }
    }
    Ok(u8::try_from(signal.load(Ordering::Relaxed)).unwrap_or(1))
}

fn pause(interval: Duration, signal: &AtomicUsize) {
    let start = Instant::now();
    while start.elapsed() < interval && signal.load(Ordering::Relaxed) == 0 {
        std::thread::sleep(
            interval
                .saturating_sub(start.elapsed())
                .min(Duration::from_millis(100)),
        );
    }
}

#[test]
fn expired_refresh_fails_and_shutdown_succeeds() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::resolve(|key| (key == "HOME").then(|| home.path().into())).unwrap();
    let signal = AtomicUsize::new(0);
    let deadline = Instant::now();
    let error = refresh(&paths, &signal, deadline).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    signal.store(143, Ordering::Relaxed);
    refresh(&paths, &signal, deadline).unwrap();
}

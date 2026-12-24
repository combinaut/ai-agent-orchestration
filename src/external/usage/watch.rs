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
    let started = Instant::now();
    let stop =
        || signal.load(Ordering::Relaxed) != 0 || started.elapsed() >= Duration::from_secs(30);
    if !enabled() || stop() {
        return Ok(());
    }
    let paths = Paths::for_settings().map_err(io::Error::other)?;
    collect::refresh(&paths.claude, &stop, false, None)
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
            crate::external::watch::Store::open(dir)
                .and_then(|mut db| {
                    db.outcome(
                        crate::watchers::Mode::Usage,
                        result.is_ok(),
                        jiff::Timestamp::now().as_second(),
                    )
                })
                .map_err(io::Error::other)?;
        }
        result?;
        if !repeat {
            break;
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

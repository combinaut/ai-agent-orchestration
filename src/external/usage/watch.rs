use super::{now, probe, read, rollouts, samples};
use crate::{domain::usage::Cache, external::settings, paths::Paths};
use signal_hook::{
    consts::{SIGINT, SIGTERM},
    flag,
};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

fn enabled() -> bool {
    match settings::usage_values() {
        Ok(v) => v["ORCH_HERDR_USAGE_AUTO_REFRESH"] != "0",
        Err(e) => {
            eprintln!("Skipping automatic usage collection: {e}");
            false
        }
    }
}

fn save(dir: &Path, path: &Path, cache: &Cache) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "{}", cache.encode())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn refresh(root: &Path, codex: &Path, stop: &dyn Fn() -> bool) -> io::Result<()> {
    let start = now();
    let dir = root.join("coordinator");
    fs::create_dir_all(&dir)?;
    let path = dir.join("usage-cache.json");
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_extension("lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => return Ok(()),
        Err(fs::TryLockError::Error(e)) => return Err(e),
    }
    let mut cache = Cache::parse(&read(&path).unwrap_or_default());
    cache.claude = samples(root, start).limits();
    let reply = probe::codex(stop);
    let observed = now();
    cache.codex(reply.as_ref(), observed, || {
        rollouts::recent(codex, observed, stop)
    });
    if cache.due(start) && !stop() {
        let report = probe::gemini(stop).unwrap_or_default();
        cache.gemini(&report, start, now());
    }
    if stop() {
        return Ok(());
    }
    save(&dir, &path, &cache)
}

fn pass(signal: &AtomicUsize) -> io::Result<()> {
    let started = Instant::now();
    let stop =
        || signal.load(Ordering::Relaxed) != 0 || started.elapsed() >= Duration::from_secs(30);
    if !enabled() || stop() {
        return Ok(());
    }
    let paths = Paths::for_settings().map_err(io::Error::other)?;
    let codex = env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| paths.claude.home().join(".codex"), PathBuf::from);
    refresh(paths.claude.root(), &codex, &stop)
}

pub(crate) fn watch(repeat: bool, interval: Duration) -> io::Result<u8> {
    let signal = Arc::new(AtomicUsize::new(0));
    let term = flag::register_usize(SIGTERM, signal.clone(), 143)?;
    let interrupt = flag::register_usize(SIGINT, signal.clone(), 130)?;
    let result = run(repeat, interval, &signal);
    signal_hook::low_level::unregister(term);
    signal_hook::low_level::unregister(interrupt);
    result
}

fn run(repeat: bool, interval: Duration, signal: &AtomicUsize) -> io::Result<u8> {
    loop {
        pass(signal)?;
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

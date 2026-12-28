use super::{Error, Mode, Result, SCAN_BUSY_EXIT, watch};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGKILL, SIGTERM},
    flag,
};
use std::{
    env,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, unix::JobExt};

pub(crate) fn run(
    mode: Mode,
    dir: &Path,
    once: bool,
    interval: Option<u64>,
    scope: Option<&str>,
) -> Result<()> {
    let _lock = watch::lock(dir, mode.name())?;
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [SIGTERM, SIGHUP, SIGINT] {
        flag::register(signal, stop.clone())?;
    }
    if matches!(mode, Mode::Cycle | Mode::Check) {
        return batch::run(mode, dir, &stop);
    }
    if mode == Mode::Inbox && !once {
        watch::Store::open(dir)?.startup_grace(jiff::Timestamp::now().as_second())?;
    }
    let (period, budget) = mode.timing();
    let (delay, feed) = cadence(mode, dir, once, interval.unwrap_or(period));
    while !stop.load(Ordering::Relaxed) {
        let result = scan(mode, dir, &stop, Duration::from_secs(budget), scope, false);
        let result = match record_outcome(mode, dir, &stop, &result) {
            Ok(()) => result,
            Err(e) if e.database_busy() => Err(e),
            Err(e) => return Err(e),
        };
        if once {
            return result;
        }
        if let Err(e) = result {
            eprintln!("{}: {e}", mode.name());
        }
        let paths = crate::paths::Paths::from_env().map_err(|e| Error::Invalid(e.to_string()))?;
        watch::log::cap(&paths.orch.logs("watchers"), mode)?;
        let until = Instant::now() + delay;
        while_waiting(until, &stop, feed.as_ref());
    }
    Ok(())
}
fn record_outcome(mode: Mode, dir: &Path, stop: &AtomicBool, result: &Result<()>) -> Result<()> {
    if matches!(mode, Mode::Inbox | Mode::Feed | Mode::Focus | Mode::Prs)
        || stop.load(Ordering::Relaxed)
        || result.as_ref().is_err_and(Error::database_busy)
    {
        return Ok(());
    }
    watch::Store::open(dir)?.outcome(mode, result.is_ok(), jiff::Timestamp::now().as_second())
}
fn while_waiting(end: Instant, stop: &AtomicBool, feed: Option<&super::feed::Feed>) {
    while Instant::now() < end && !stop.load(Ordering::Relaxed) {
        if feed.is_some_and(super::feed::Feed::changed) {
            break;
        }
        std::thread::park_timeout(
            end.saturating_duration_since(Instant::now())
                .min(Duration::from_millis(200)),
        );
    }
}
fn scan(
    mode: Mode,
    dir: &Path,
    stop: &AtomicBool,
    budget: Duration,
    scope: Option<&str>,
    preview: bool,
) -> Result<()> {
    let end = Instant::now() + budget;
    let mut cmd = Exec::cmd(env::current_exe()?)
        .args(["watch", mode.name(), "--scan", "--state-dir"])
        .arg(dir)
        .env_remove("ORCH_WATCH_PREVIEW")
        .env(
            "ORCH_SCAN_END",
            crate::external::github::now()
                .after(budget.as_secs_f64() - 1.)
                .mono
                .to_string(),
        )
        .env("ORCH_WATCH_PID", std::process::id().to_string())
        .setpgid();
    if let Some(query) = scope {
        cmd = cmd.env("ORCH_WATCHERS_PR_SCOPE", query);
    }
    if preview {
        cmd = cmd.env("ORCH_WATCH_PREVIEW", "1");
    }
    let job = cmd.start()?;
    let result = wait(&job, end, stop);
    if !matches!(result, Ok(()) | Err(Error::Child(_) | Error::ScanBusy)) {
        stop_scan(&job);
    }
    result
}
fn wait(job: &subprocess::Job, end: Instant, stop: &AtomicBool) -> Result<()> {
    while Instant::now() < end && !stop.load(Ordering::Relaxed) {
        let Some(status) = job.wait_timeout(Duration::from_millis(100))? else {
            continue;
        };
        return match status.code() {
            Some(0) => Ok(()),
            Some(code) if code == u32::from(SCAN_BUSY_EXIT) => Err(Error::ScanBusy),
            code => Err(Error::Child(
                code.and_then(|v| u8::try_from(v).ok()).unwrap_or(1),
            )),
        };
    }
    Err(Error::Invalid(
        "watcher deadline exceeded or stopped".into(),
    ))
}
fn cadence(
    mode: Mode,
    dir: &Path,
    once: bool,
    period: u64,
) -> (Duration, Option<super::feed::Feed>) {
    let feed = if mode == Mode::Feed && !once {
        super::feed::Feed::attach(dir)
            .map_err(|e| eprintln!("feed events unavailable: {e}"))
            .ok()
    } else {
        None
    };

    let delay = Duration::from_secs(if mode == Mode::Feed {
        period.clamp(1, 10)
    } else {
        period
    });
    (delay, feed)
}
fn stop_scan(job: &subprocess::Job) {
    let _ = job.send_signal_group(SIGTERM);
    std::thread::sleep(Duration::from_millis(250));
    let _ = job.send_signal_group(SIGKILL);
    let _ = job.wait_timeout(Duration::from_secs(1));
    job.detach();
}
mod batch;

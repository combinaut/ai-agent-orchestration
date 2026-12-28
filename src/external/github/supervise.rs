use super::{Error, Result, Time, files, now};
use rustix::process::{Signal, getpgrp, getpid, kill_current_process_group};
use serde_json::json;
use signal_hook::{consts::SIGTERM, flag};
use std::{
    env,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use subprocess::Exec;

fn variable(key: &str) -> Result<String> {
    env::var(key).map_err(|e| Error::Message(e.to_string()))
}
fn deadline(key: &str) -> Result<f64> {
    variable(key)?
        .parse::<f64>()
        .ok()
        .filter(|t| t.is_finite())
        .ok_or_else(|| Error::Message("invalid deadline".into()))
}
fn publish(pid: u32) -> Result<()> {
    let start = now();
    let holder = variable("GITHUB_POLL_HOLDER")?;
    let state = variable("GITHUB_POLL_STATE")?;
    let path = Path::new(&state);
    files::save(
        Path::new(&holder),
        &json!({"pid":std::process::id(),"gh_pid":pid,"since":start.wall,"monotonic":start.mono}),
    )?;
    let mut data = files::read(path)?;
    data["pending_start"] = json!(false);
    data["last_started"] = json!(start.wall);
    data["last_monotonic"] = json!(start.mono);
    files::save(path, &data)
}
pub(crate) fn supervise() -> Result<u8> {
    if getpid() != getpgrp() {
        return Err(Error::Message(
            "missing private GitHub process group".into(),
        ));
    }
    let end = Time {
        wall: deadline("GITHUB_POLL_DEADLINE")?,
        mono: deadline("GITHUB_POLL_MONOTONIC_DEADLINE")?,
    };
    if end.left(now()) <= 0.1 {
        return Ok(124);
    }
    let stop = Arc::new(AtomicBool::new(false));
    flag::register(SIGTERM, Arc::clone(&stop))?;
    let mut job = Exec::cmd("gh")
        .args(env::args_os().skip(2))
        .start()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::Message("gh not found on PATH".into())
            } else {
                error.into()
            }
        })?;
    let result = publish(job.pid()).and_then(|()| wait(&mut job, end, &stop));
    if let Err(error) = &result {
        eprintln!("{error}");
        let _ = job.kill();
        let _ = job.wait();
        let _ = kill_current_process_group(Signal::KILL);
    }
    job.detach();
    result
}
fn wait(job: &mut subprocess::Job, end: Time, stop: &AtomicBool) -> Result<u8> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Message("gh interrupted".into()));
        }
        let left = end.left(now()) - 0.1;
        if left <= 0. {
            return Err(Error::Message("gh deadline exceeded".into()));
        }
        let Some(status) = job.wait_timeout(Duration::from_secs_f64(left.min(0.05)))? else {
            continue;
        };
        if status.signal().is_some() {
            return Err(Error::Message("gh interrupted".into()));
        }
        return Ok(status
            .code()
            .and_then(|c| u8::try_from(c).ok())
            .unwrap_or(1));
    }
}

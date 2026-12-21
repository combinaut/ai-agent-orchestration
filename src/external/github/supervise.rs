use super::{Error, Result, Time, files, now};
use rustix::process::{Signal, getpgrp, getpid, kill_current_process_group};
use serde_json::json;
use std::{env, path::Path, time::Duration};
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
    let job = Exec::cmd("gh")
        .args(env::args_os().skip(2))
        .start()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::Message("gh not found on PATH".into())
            } else {
                error.into()
            }
        })?;
    job.detach();
    let result = publish(job.pid()).and_then(|()| wait(&job, end));
    if let Err(error) = &result {
        eprintln!("{error}");
        let _ = kill_current_process_group(Signal::KILL);
    }
    result
}
fn wait(job: &subprocess::Job, end: Time) -> Result<u8> {
    loop {
        let left = end.left(now()) - 0.1;
        if left <= 0. {
            return Err(Error::Message("gh deadline exceeded".into()));
        }
        let Some(status) = job.wait_timeout(Duration::from_secs_f64(left.min(0.1)))? else {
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

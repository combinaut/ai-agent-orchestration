use super::{Error, Layout, PathBuf, conflict, fs, journal};
use crate::external::setup::is_endpoint;
use rustix::process::{Pid, Signal, kill_process, test_kill_process};

fn heartbeat(layout: &Layout) -> PathBuf {
    layout
        .claude()
        .join("coordinator/watchers/prod-context/coordinator-feed.monitor")
}

fn follower(layout: &Layout) -> Result<Option<Pid>, Error> {
    let beat = heartbeat(layout);
    if !beat.try_exists()? || beat.is_symlink() || is_endpoint(&beat.metadata()?) {
        return Ok(None);
    }
    Ok(fs::read_to_string(beat)?
        .split_whitespace()
        .nth(4)
        .and_then(|s| s.parse().ok())
        .filter(|&p| p > 1)
        .and_then(Pid::from_raw)
        .filter(|&p| test_kill_process(p).is_ok()))
}

fn identity(layout: &Layout, pid: Pid) -> Result<Option<String>, Error> {
    let out = super::super::child::run("/bin/ps", |c| {
        c.args([
            "-ww",
            "-p",
            &pid.as_raw_pid().to_string(),
            "-o",
            "lstart=,command=",
        ])
    })?;
    if !out.status.success() && test_kill_process(pid).is_ok() {
        return Err(Error::Probe("cannot verify Monitor process".into()));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let state = layout.orch.join("state/watchers/coordinator-feed.monitor");
    let matches = [heartbeat(layout), state].iter().any(|beat| {
        let feed = beat.with_extension("log");
        text.trim_end().ends_with(&format!(
            "/feed_follow.py {} {}",
            feed.display(),
            beat.display()
        ))
    });
    Ok(matches.then(|| format!("{} {text}", pid.as_raw_pid())))
}

fn record(layout: &Layout) -> PathBuf {
    layout.orch.join("setup/journal/monitor")
}

pub(super) fn stop(layout: &Layout) -> Result<(), Error> {
    let Some(pid) = follower(layout)? else {
        return Ok(());
    };
    let Some(id) = identity(layout, pid)? else {
        return Ok(());
    };
    let file = record(layout);
    if !file.try_exists()? {
        journal::save(&file, id.as_bytes())?;
    }
    if file.is_symlink() || fs::read_to_string(&file)? != id {
        return Err(conflict(&file));
    }
    kill_process(pid, Signal::STOP).map_err(std::io::Error::from)?;
    Ok(())
}

pub(in crate::external::setup) fn resume(layout: &Layout) -> Result<(), Error> {
    let file = record(layout);
    if !file.try_exists()? {
        return Ok(());
    }
    let id = fs::read_to_string(&file)?;
    let Some(pid) = follower(layout)? else {
        return missing(&file);
    };
    if identity(layout, pid)?.as_ref() != Some(&id) {
        return missing(&file);
    }
    kill_process(pid, Signal::CONT).map_err(std::io::Error::from)?;
    fs::remove_file(file)?;
    Ok(())
}

fn missing(file: &std::path::Path) -> Result<(), Error> {
    fs::remove_file(file)?;
    Err(Error::Services(
        "Coordinator Monitor exited. Restart orch watch feed in the Coordinator.".into(),
    ))
}

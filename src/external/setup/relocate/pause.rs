use super::super::{
    apply::services::{Mode, manage},
    machine,
};
use super::{
    Error, Facts, Layout, Path, complete, conflict, fs, inspect, journal, paths, symlink, validate,
};
use rustix::process::{Pid, test_kill_process};

pub(in crate::external::setup) fn owner(
    layout: &Layout,
    owned: bool,
) -> Result<Option<u32>, Error> {
    for lock in [
        layout.claude().join(".orch-install.lock"),
        layout.orch.join("setup/install.lock"),
    ] {
        if let Some(pid) = machine::lock(&lock)?
            && (!owned || pid != std::process::id())
        {
            return Ok(Some(pid));
        }
    }
    Ok(None)
}

pub(in crate::external::setup) fn plan(
    layout: &Layout,
    skip: bool,
) -> Result<(bool, paths::Pairs), Error> {
    validate(layout)?;
    if skip {
        return Ok((false, vec![]));
    }
    let moves = inspect(layout)?;
    Ok((
        !complete(&layout.orch)? || super::aliases::missing(layout)?,
        moves,
    ))
}

fn idle(path: &Path, index: usize) -> Result<(), Error> {
    if !path.try_exists()? {
        return Ok(());
    }
    let text = fs::read_to_string(path)?;
    let pid = text
        .split_whitespace()
        .nth(index)
        .and_then(|s| s.parse().ok())
        .filter(|&p| p > 0)
        .and_then(Pid::from_raw);
    if pid.is_some_and(|p| test_kill_process(p) != Err(rustix::io::Errno::SRCH)) {
        return Err(Error::Refused(format!(
            "pause the writer at {} and rerun setup",
            path.display()
        )));
    }
    Ok(())
}

fn sessions(layout: &Layout) -> Result<(), Error> {
    for file in super::list(&layout.claude().join("sessions"))? {
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let pid = file
            .file_stem()
            .and_then(|s| s.to_str()?.parse().ok())
            .filter(|&p| p > 0)
            .and_then(Pid::from_raw);
        if pid.is_some_and(|p| test_kill_process(p) != Err(rustix::io::Errno::SRCH)) {
            return Err(Error::Refused(format!(
                "close the active Claude session at {} before migration",
                file.display()
            )));
        }
    }
    Ok(())
}

fn reports(layout: &Layout) -> Result<(), Error> {
    let old = layout.claude().join("worker-reports");
    if old.try_exists()? {
        return Ok(());
    }
    let dest = layout.orch.join("reports");
    if dest.is_symlink() {
        return Err(conflict(&dest));
    }
    fs::create_dir_all(&dest)?;
    symlink(dest, old)?;
    Ok(())
}

pub(in crate::external::setup) fn pause(facts: &Facts) -> Result<(), Error> {
    if !facts.switching || complete(&facts.layout.orch)? {
        return Ok(());
    }
    let layout = &facts.layout;
    if facts.units.migration_pending {
        return Err(Error::Refused(
            "stop legacy watcher jobs before migration".into(),
        ));
    }
    if !facts.relocation.is_empty() || layout.orch.join("setup/journal/services").try_exists()? {
        sessions(layout)?;
    }
    idle(&layout.claude().join("heavy-slots/.lock/pid"), 0)?;
    idle(
        &layout
            .claude()
            .join("coordinator/watchers/prod-context/coordinator-feed.monitor"),
        4,
    )?;
    stop(facts)?;
    reports(layout)
}

fn stop(facts: &Facts) -> Result<(), Error> {
    let layout = &facts.layout;
    let running: Vec<_> = facts
        .units
        .services
        .iter()
        .filter_map(|(p, active)| active.then_some(p))
        .collect();
    let record = layout.orch.join("setup/journal/services");
    if !record.try_exists()? {
        journal::save(&record, serde_json::json!(running).to_string().as_bytes())?;
    }
    for service in running {
        manage(facts, service, Mode::Stop)?;
    }
    Ok(())
}

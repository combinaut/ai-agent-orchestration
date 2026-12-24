use super::super::{
    apply::services::{Mode, manage},
    machine,
};
use super::{
    Error, Facts, Layout, Path, complete, conflict, fs, inspect, journal, paths, validate,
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

pub(crate) fn session_note(layout: &Layout) -> &'static str {
    let live = super::list(&layout.claude().join("sessions"))
        .unwrap_or_default()
        .iter()
        .any(|file| {
            file.extension().is_some_and(|e| e == "json")
                && file
                    .file_stem()
                    .and_then(|s| s.to_str()?.parse().ok())
                    .filter(|&p| p > 0)
                    .and_then(Pid::from_raw)
                    .is_some_and(|p| test_kill_process(p) != Err(rustix::io::Errno::SRCH))
        });
    if live {
        "Live Claude sessions can stay open. Setup pauses orchestration writes."
    } else {
        ""
    }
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
    if fs::read_link(&old).is_ok_and(|p| p == dest) {
        return Ok(());
    }
    super::aliases::create(layout, &old, &dest)?;
    Ok(())
}

pub(in crate::external::setup) fn pause(facts: &Facts) -> Result<(), Error> {
    if !facts.switching {
        return Ok(());
    }
    let layout = &facts.layout;
    if !complete(&layout.orch)? {
        stop(facts)?;
    }
    reports(layout)
}

pub(super) fn stop(facts: &Facts) -> Result<(), Error> {
    let layout = &facts.layout;
    let running: Vec<_> = facts
        .units
        .services
        .iter()
        .filter_map(|(p, active)| active.then_some(p))
        .collect();
    idle(&layout.claude().join("heavy-slots/.lock/pid"), 0)?;
    let record = layout.orch.join("setup/journal/services");
    if !record.try_exists()? {
        journal::save(&record, serde_json::json!(running).to_string().as_bytes())?;
    }
    for service in running {
        manage(facts, service, Mode::Pause)?;
    }
    super::monitor::stop(layout)
}

pub(in crate::external::setup) fn recover(facts: &Facts) -> Result<(), Error> {
    let root = &facts.layout.orch;
    let record = root.join("setup/journal/services");
    if !facts.switching || !record.try_exists()? || facts.units.home_mismatch() {
        return Ok(());
    }
    if complete(root)? {
        let current = machine::installed(&facts.layout)?;
        let off = facts
            .units
            .services
            .iter()
            .any(|(p, active)| *active && current.services.get(p) != Some(&true));
        if off {
            return Err(Error::Probe("Some paused watchers are off.".into()));
        }
        return Ok(());
    }
    restart(facts, &record)
}

fn restart(facts: &Facts, record: &Path) -> Result<(), Error> {
    let running: Vec<std::path::PathBuf> =
        serde_json::from_slice(&fs::read(record)?).map_err(|_| conflict(record))?;
    let mut errors = vec![];
    if running.is_empty() {
        return Ok(());
    }
    let active = machine::installed(&facts.layout)?;
    for service in &running {
        if service.parent() != Some(&facts.units.service_dir) {
            return Err(conflict(record));
        }
        if active.services.get(service) == Some(&true) {
            continue;
        }
        let mode = if facts.layout.system == crate::domain::setup::System::Linux {
            Mode::Restart
        } else {
            Mode::Register
        };
        if let Err(e) = manage(facts, service, mode) {
            errors.push(format!("{}: {e}", service.display()));
        }
    }
    let started = machine::installed(&facts.layout)?;
    for service in running {
        if started.services.get(&service) != Some(&true) {
            errors.push(format!("{} is not running", service.display()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(Error::Services(errors.join("\n")))
    }
}

pub(in crate::external::setup) fn resume(facts: &Facts) -> Result<(), Error> {
    let layout = &facts.layout;
    let monitor = super::monitor::resume(layout);
    let marker = layout.orch.join("setup/journal/restart");
    if complete(&layout.orch)? && marker.try_exists()? {
        if super::super::service_home::allows(&layout.home) {
            restart(facts, &layout.orch.join("setup/journal/services"))?;
        }
        fs::remove_file(marker)?;
    }
    monitor
}

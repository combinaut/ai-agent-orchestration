use super::super::{Source, machine};
use super::{Action, BTreeMap, Error, Facts, Path, PathBuf, System, read, run, variable};
use crate::domain::{
    settings::{self, Layer},
    setup::substitute,
};
mod launch;

fn tool_values(facts: &Facts, text: &str) -> Result<settings::Values, Error> {
    let home = &facts.layout.home.to_string_lossy();
    let layer = Layer::parse("settings".into(), text, home, &mut vec![])?;
    let mut values = settings::resolve(home, &settings::exports(variable), &layer);
    values.insert(
        "ORCH_EXECUTABLE",
        std::env::current_exe()?.display().to_string(),
    );
    if let Some(p) = &facts.units.legacy_repo {
        values.insert("ORCH_LEGACY_MAP_REPO", p.display().to_string());
    }
    Ok(values)
}

fn template(facts: &Facts, text: &str) -> Result<String, Error> {
    let mut rendered = String::new();
    let mut rest = text;
    while let Some((prefix, tail)) = rest.split_once("@ORCH_") {
        let (key, after) = tail
            .split_once('@')
            .ok_or_else(|| Error::Refused("invalid service template".into()))?;
        let value = substitute(facts, key)
            .filter(|s| !s.is_empty() && !s.contains(['\n', '\r']))
            .ok_or_else(|| Error::Refused(format!("watcher needs ORCH_{key}")))?;
        rendered.push_str(prefix);
        rendered.push_str(&value);
        rest = after;
    }
    rendered.push_str(rest);
    Ok(rendered)
}

pub(super) fn render(
    facts: &Facts,
    actions: &[Action],
    config: &str,
    files: &mut BTreeMap<PathBuf, String>,
) -> Result<(), Error> {
    if facts.links_only {
        return Ok(());
    }
    render_host(facts, files)?;
    if !facts.settings.services_enabled() {
        return Ok(());
    }
    let values = tool_values(facts, config)?;

    let mut context = Facts::default();
    context.layout.orch.clone_from(&facts.layout.orch);
    context.layout.home.clone_from(&facts.layout.home);
    context.layout.system = match facts.layout.system {
        System::Linux => System::Linux,
        System::Mac => System::Mac,
    };
    context.settings.path.clone_from(&facts.settings.path);
    context.settings.placeholders = values.into_iter().map(|(k, v)| (k.into(), v)).collect();
    super::super::settings::watcher_defaults(
        &facts.layout.home,
        &mut context.settings.placeholders,
    );
    for action in actions {
        let Action::Write(path) = action else {
            continue;
        };
        if let Some(text) = facts.units.templates.get(path) {
            files.insert(path.clone(), template(&context, text)?);
        } else if path.starts_with(&facts.units.service_dir) {
            copied(facts, path, files)?;
        }
    }
    Ok(())
}
fn copied(facts: &Facts, path: &Path, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Error> {
    let Some((source, _)) = facts
        .units
        .templates
        .iter()
        .find(|(p, _)| p.file_name() == path.file_name())
    else {
        return Ok(());
    };
    let body = match files.get(source) {
        Some(s) => s.clone(),
        None => read(source)?,
    };
    files.insert(path.into(), body);
    Ok(())
}

pub(super) fn revision(facts: &Facts) -> Result<String, Error> {
    let source = Source {
        root: facts.layout.repo.clone(),
        revision: "HEAD",
    };
    Ok(format!(
        "{}\n",
        machine::revision(&source, &facts.settings)?
    ))
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub(in crate::external::setup) enum Mode {
    Register,
    Pause,
    Stop,
    Restart,
}

pub(in crate::external::setup) fn manage(
    facts: &Facts,
    path: &Path,
    mode: Mode,
) -> Result<(), Error> {
    control(&facts.layout.system, &facts.units.service_dir, path, mode)
}
pub(in crate::external::setup) fn unregister(path: &Path) -> Result<(), Error> {
    let system = if cfg!(target_os = "macos") {
        System::Mac
    } else {
        System::Linux
    };
    control(&system, super::parent(path)?, path, Mode::Stop)
}
fn control(system: &System, dir: &Path, path: &Path, mode: Mode) -> Result<(), Error> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| Error::Refused("invalid service name".into()))?;
    if *system == System::Linux {
        return systemd(path, name, mode, |args| {
            run(Path::new("systemctl"), args).map(drop)
        });
    }
    let domain = format!("gui/{}", rustix::process::getuid().as_raw());
    let label = format!("{domain}/{}", name.trim_end_matches(".plist"));
    let ctl = |args: &[&str]| run(Path::new("launchctl"), args);
    if mode == Mode::Restart {
        return ctl(&["kickstart", "-k", &label]).map(drop);
    }
    if ctl(&["print", &label]).is_ok() {
        ctl(&["bootout", &label]).map_err(|e| {
            Error::Probe(format!(
                "{e}. Run launchctl bootout {label} then run orch setup again"
            ))
        })?;
        launch::wait_unloaded(&label)?;
    }
    if mode == Mode::Register {
        let file = dir.join(name);
        launch::start(&domain, &label, &file)?;
    }
    Ok(())
}

fn systemd(
    path: &Path,
    name: &str,
    mode: Mode,
    mut ctl: impl FnMut(&[&str]) -> Result<(), Error>,
) -> Result<(), Error> {
    if mode == Mode::Pause {
        return ctl(&["--user", "stop", name]);
    }
    if mode == Mode::Stop {
        return ctl(&["--user", "disable", "--now", name]);
    }
    if name.ends_with("legacy-map.service") {
        ctl(&["--user", "link", &path.to_string_lossy()])?;
        return ctl(&["--user", "daemon-reload"]);
    }
    ctl(&["--user", "daemon-reload"])?;
    if mode == Mode::Register {
        ctl(&["--user", "enable", "--now", &path.to_string_lossy()])?;
    }
    ctl(&["--user", "restart", name])
}
fn render_host(facts: &Facts, files: &mut BTreeMap<PathBuf, String>) -> Result<(), Error> {
    if let Some(host) = &facts.integration.host {
        files.insert(host.launcher.clone(), host.script.clone());
        files.insert(
            host.manifest.clone(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&host.contents).map_err(std::io::Error::other)?
            ),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests;

use super::super::{Source, machine};
use super::{Action, BTreeMap, Error, Facts, Path, PathBuf, System, read, run, variable};
use crate::domain::{
    settings::{self, Layer},
    setup::{quote, substitute},
};
use serde_json::json;
mod launch;

fn tool_values(facts: &Facts, text: &str) -> Result<settings::Values, Error> {
    let home = &facts.layout.home.to_string_lossy();
    let layer = Layer::parse("settings".into(), text, home, &mut vec![])?;
    let mut values = settings::resolve(home, &settings::exports(variable), &layer);
    values.insert(
        "ORCH_EXECUTABLE",
        std::env::current_exe()?.display().to_string(),
    );
    let python = machine::interpreter(Some(&values["ORCH_PYTHON3"]))?;
    values.insert("ORCH_SERVICE_PYTHON", python.display().to_string());
    if facts.units.legacy_scan
        && let Some(p) = machine::first_repo(&facts.layout)?
    {
        values.insert("ORCH_LEGACY_MAP_REPO", p.display().to_string());
    }
    Ok(values)
}

fn chrome(facts: &Facts, values: &settings::Values, files: &mut BTreeMap<PathBuf, String>) {
    let Some(profile) = &facts.integration.chrome else {
        return;
    };
    let launcher = facts.layout.orch.join("state/pr-tabs/pr-tabs-host");
    let manifest = json!({"name":"orch.pr_tabs","description":"gh access for the PR tabs extension",
        "path":launcher,"type":"stdio","allowed_origins":["chrome-extension://dkchnpimpkalielhfanmgikajmfconfa/"]});
    files.insert(
        profile.join("NativeMessagingHosts/orch.pr_tabs.json"),
        format!("{manifest:#}\n"),
    );
    let path = quote(Path::new(&values["ORCH_PATH"]));
    let config = quote(&facts.settings.path);
    let python = quote(Path::new(&values["ORCH_SERVICE_PYTHON"]));
    let host = quote(
        &facts
            .layout
            .repo
            .join("chrome/pr-tabs/host/pr_tabs_host.py"),
    );
    let logs = quote(&facts.layout.orch.join("logs/pr-tabs/host.log"));
    let owners = quote(&facts.layout.orch.join("state/pr-tabs/owners.json"));
    files.insert(launcher,format!("#!/bin/bash\nexport PATH={path}\nexport ORCH_CONFIG={config}\nexport ORCH_PYTHON3={python}\nexport PR_TABS_LOG={logs}\nexport ORCH_PR_TABS_OWNERS={owners}\nexec {python} {host}\n"));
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
    if facts.links_only || !facts.settings.services_enabled() && facts.integration.chrome.is_none()
    {
        return Ok(());
    }
    let values = tool_values(facts, config)?;
    chrome(facts, &values, files);
    let mut context = Facts::default();
    context.layout.orch.clone_from(&facts.layout.orch);
    context.layout.home.clone_from(&facts.layout.home);
    context.layout.system = match facts.layout.system {
        System::Linux => System::Linux,
        System::Mac => System::Mac,
    };
    context.settings.path.clone_from(&facts.settings.path);
    context.settings.placeholders = values.into_iter().map(|(k, v)| (k.into(), v)).collect();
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
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| Error::Refused("invalid service name".into()))?;
    if facts.layout.system == System::Linux {
        return systemd(path, name, mode);
    }
    let domain = format!("gui/{}", rustix::process::getuid().as_raw());
    let label = format!("{domain}/{}", name.trim_end_matches(".plist"));
    let ctl = |args: &[&str]| run(Path::new("launchctl"), args);
    if mode == Mode::Restart {
        return ctl(&["kickstart", "-k", &label]).map(drop);
    }
    if ctl(&["print", &label]).is_ok() {
        ctl(&["bootout", &label])?;
        wait_unloaded(&label)?;
    }
    if mode == Mode::Register {
        let file = facts.units.service_dir.join(name);
        launch::start(&domain, &label, &file)?;
    }
    Ok(())
}

fn wait_unloaded(label: &str) -> Result<(), Error> {
    for _ in 0..40 {
        let output = super::child::run("launchctl", |c| c.args(["print", label]))?;
        if !output.status.success() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err(Error::Probe(format!("still loaded: {label}")))
}

fn systemd(path: &Path, name: &str, mode: Mode) -> Result<(), Error> {
    let ctl = |args: &[&str]| run(Path::new("systemctl"), args);
    if mode == Mode::Pause {
        return ctl(&["--user", "stop", name]).map(drop);
    }
    if mode == Mode::Stop {
        return ctl(&["--user", "disable", "--now", name]).map(drop);
    }
    if name.ends_with("legacy-map.service") {
        ctl(&["--user", "link", &path.to_string_lossy()])?;
        return ctl(&["--user", "daemon-reload"]).map(drop);
    }
    ctl(&["--user", "daemon-reload"])?;
    if mode == Mode::Register {
        ctl(&["--user", "enable", "--now", &path.to_string_lossy()])?;
    }
    ctl(&["--user", "restart", name]).map(drop)
}

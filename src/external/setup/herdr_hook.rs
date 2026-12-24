use super::{Error, Facts, Herdr, Layout, Path, PathBuf, apply, child, fs, io, variable};
use serde_json::Value;
use subprocess::Exec;

pub(crate) const STATUS: [&str; 2] = ["integration", "status"];
use crate::domain::setup::HerdrHook;
mod target;
pub(super) use target::target;

#[derive(PartialEq, Eq)]
pub(crate) enum Status {
    Current,
    Missing,
    Outdated,
    Unavailable,
}

pub(super) fn claude_config() -> io::Result<Option<PathBuf>> {
    variable("CLAUDE_CONFIG_DIR")
        .map(std::path::absolute)
        .transpose()
}

fn registered(doc: &Value, hook: &Path) -> bool {
    doc["hooks"]["SessionStart"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["hooks"].as_array().into_iter().flatten())
        .any(|entry| {
            entry["type"] == "command"
                && entry["command"]
                    .as_str()
                    .and_then(shlex::split)
                    .is_some_and(|args| {
                        matches!(args.as_slice(), [bash, path, mode]
                        if bash == "bash" && Path::new(path) == hook && mode == "session")
                    })
        })
}

pub(crate) fn status(text: &str, dir: &Path, hook: HerdrHook) -> Status {
    let Some(line) = text.lines().find_map(|line| {
        line.strip_prefix(hook.provider())
            .and_then(|s| s.strip_prefix(": "))
    }) else {
        return Status::Unavailable;
    };
    if line.starts_with("outdated ") {
        return Status::Outdated;
    }
    if line.starts_with("not installed ") {
        return Status::Missing;
    }
    if !line.starts_with("current ") {
        return Status::Unavailable;
    }
    match target::registered_hook(dir, hook) {
        Ok(true) => Status::Current,
        Ok(false) => Status::Missing,
        Err(_) => Status::Unavailable,
    }
}

pub(crate) fn command(bin: &Path, args: &[&str], dir: &Path, hook: HerdrHook) -> Exec {
    let key = match hook {
        HerdrHook::Claude => "CLAUDE_CONFIG_DIR",
        HerdrHook::Codex => "CODEX_HOME",
    };
    Exec::cmd(bin).args(args).env(key, dir)
}

fn run(bin: &Path, args: &[&str], dir: &Path, hook: HerdrHook) -> Result<String, Error> {
    let output = child::run(bin, |_| command(bin, args, dir, hook))?;
    apply::check(&format!("herdr {}", args.join(" ")), &output)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn pending(layout: &Layout, herdr: &Herdr) -> Vec<HerdrHook> {
    HerdrHook::ALL
        .into_iter()
        .filter(|&hook| *herdr == Herdr::Install || !current(layout, hook).unwrap_or(false))
        .collect()
}

fn current(layout: &Layout, hook: HerdrHook) -> Result<bool, Error> {
    let dir = config_dir(layout, hook);
    let text = run(&super::herdr_binary(&layout.home), &STATUS, &dir, hook)?;
    Ok(status(&text, &dir, hook) == Status::Current)
}

fn config_dir(layout: &Layout, hook: HerdrHook) -> PathBuf {
    match hook {
        HerdrHook::Claude => layout
            .claude_config
            .clone()
            .unwrap_or_else(|| layout.claude()),
        HerdrHook::Codex => layout.codex.clone(),
    }
}

pub(super) fn install(home: &Path, dir: &Path, hook: HerdrHook) -> Result<(), Error> {
    let bin = super::herdr_binary(home);
    fs::create_dir_all(dir)?;
    run(
        &bin,
        &["integration", "install", hook.provider()],
        dir,
        hook,
    )?;
    if status(&run(&bin, &STATUS, dir, hook)?, dir, hook) != Status::Current {
        return Err(Error::Probe(format!(
            "Herdr did not register its {} hook",
            hook.provider()
        )));
    }
    Ok(())
}

pub(super) fn uninstall(home: &Path, dir: &Path, hook: HerdrHook) -> Result<Option<String>, Error> {
    let bin = super::herdr_binary(home);
    if !bin.is_file() {
        return Ok(Some("Herdr was not found".into()));
    }
    let config = dir.join("config.toml");
    if hook == HerdrHook::Codex && config.is_symlink() {
        return Ok(Some(format!("{} is a symbolic link", config.display())));
    }
    target::validate(dir, hook)?;
    run(
        &bin,
        &["integration", "uninstall", hook.provider()],
        dir,
        hook,
    )?;
    Ok(None)
}

pub(super) fn repair(home: &Path, hook: HerdrHook) -> Result<(), Error> {
    let settings = super::settings::settings(home, None, false)?;
    if !settings.herdr || !hook.enabled(&settings) {
        return Err(Error::Refused(format!(
            "Herdr and {} must be enabled in setup.",
            hook.provider()
        )));
    }
    let layout = super::layout(home.into(), &settings)?;
    if !super::relocate::complete(&layout.orch)? {
        return Err(Error::Refused("Run orch setup before repairs".into()));
    }
    let _lock = super::session::Lock::acquire(layout.orch.join("setup/install.lock"))?;
    if current(&layout, hook)? {
        return Ok(());
    }
    let mut record = Some(super::uninstall::Record::load(&layout.orch)?);
    let facts = Facts {
        layout,
        settings,
        ..Facts::default()
    };
    super::transaction::Transaction::default().install_herdr_hook(&facts, &mut record, hook)
}

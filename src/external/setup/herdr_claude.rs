use super::{Error, Facts, Herdr, Layout, Path, PathBuf, apply, child, fs, io, variable};
use serde_json::Value;
use subprocess::Exec;

pub(crate) const STATUS: [&str; 2] = ["integration", "status"];
const HOOK: &str = "hooks/herdr-agent-state.sh";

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

fn settings(dir: &Path) -> Result<Value, Error> {
    let path = dir.join("settings.json");
    let doc: Value = match fs::metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => {
            return Ok(serde_json::json!({}));
        }
        Ok(meta) if meta.is_file() && meta.len() <= 16 * 1024 * 1024 => {
            serde_json::from_slice(&fs::read(&path)?).map_err(io::Error::other)?
        }
        _ => return Err(Error::Refused(format!("Check {}", path.display()))),
    };
    if !doc.is_object()
        || !(doc["hooks"].is_null() || doc["hooks"].is_object())
        || !(doc["hooks"]["SessionStart"].is_null() || doc["hooks"]["SessionStart"].is_array())
    {
        return Err(Error::Refused(format!(
            "Check Claude hooks in {}",
            path.display()
        )));
    }
    Ok(doc)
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

pub(crate) fn status(text: &str, dir: &Path) -> Status {
    let Some(line) = text.lines().find_map(|line| line.strip_prefix("claude: ")) else {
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
    match settings(dir) {
        Ok(doc) if registered(&doc, &dir.join(HOOK)) => Status::Current,
        Ok(_) => Status::Missing,
        Err(_) => Status::Unavailable,
    }
}

pub(crate) fn command(bin: &Path, args: &[&str], dir: &Path) -> Exec {
    Exec::cmd(bin).args(args).env("CLAUDE_CONFIG_DIR", dir)
}

fn run(bin: &Path, args: &[&str], dir: &Path) -> Result<String, Error> {
    let output = child::run(bin, |_| command(bin, args, dir))?;
    apply::check(&format!("herdr {}", args.join(" ")), &output)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn needs_install(layout: &Layout, herdr: &Herdr) -> bool {
    if *herdr == Herdr::Install {
        return true;
    }
    let dir = config_dir(layout);
    !matches!(
        run(&super::herdr_binary(&layout.home), &STATUS, &dir),
        Ok(text) if status(&text, &dir) == Status::Current
    )
}

fn config_dir(layout: &Layout) -> PathBuf {
    layout
        .claude_config
        .clone()
        .unwrap_or_else(|| layout.claude())
}

pub(super) fn target(layout: &Layout) -> Result<(PathBuf, PathBuf, PathBuf, bool), Error> {
    let dir = config_dir(layout);
    let hook = dir.join(HOOK);
    let doc = settings(&dir)?;
    let path = dir.join("settings.json");
    let path = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path
    };
    check_hook(&hook)?;
    let own = !hook.try_exists()? && !registered(&doc, &hook);
    Ok((dir, hook, path, own))
}

fn check_hook(hook: &Path) -> Result<(), Error> {
    if hook.is_symlink() || hook.try_exists()? && !hook.is_file() {
        return Err(Error::Refused(format!("Check {}", hook.display())));
    }
    Ok(())
}

pub(super) fn install(home: &Path, dir: &Path) -> Result<(), Error> {
    let bin = super::herdr_binary(home);
    fs::create_dir_all(dir)?;
    run(&bin, &["integration", "install", "claude"], dir)?;
    if status(&run(&bin, &STATUS, dir)?, dir) != Status::Current {
        return Err(Error::Probe(
            "Herdr did not register its Claude hook".into(),
        ));
    }
    Ok(())
}

pub(super) fn uninstall(home: &Path, dir: &Path) -> Result<(), Error> {
    check_hook(&dir.join(HOOK))?;
    settings(dir)?;
    run(
        &super::herdr_binary(home),
        &["integration", "uninstall", "claude"],
        dir,
    )?;
    Ok(())
}

pub(super) fn repair(home: &Path) -> Result<(), Error> {
    let settings = super::settings::settings(home, None, false)?;
    if !settings.herdr || !settings.claude {
        return Err(Error::Refused(
            "Herdr and Claude must be enabled in setup.".into(),
        ));
    }
    let layout = super::layout(home.into(), &settings)?;
    if !super::relocate::complete(&layout.orch)? {
        return Err(Error::Refused("Run orch setup before repairs".into()));
    }
    let _lock = super::session::Lock::acquire(layout.orch.join("setup/install.lock"))?;
    let dir = config_dir(&layout);
    let text = run(&super::herdr_binary(home), &STATUS, &dir)?;
    if status(&text, &dir) == Status::Current {
        return Ok(());
    }
    let mut record = Some(super::uninstall::Record::load(&layout.orch)?);
    let facts = Facts {
        layout,
        settings,
        ..Facts::default()
    };
    super::transaction::Transaction::default().install_herdr_claude(&facts, &mut record)
}

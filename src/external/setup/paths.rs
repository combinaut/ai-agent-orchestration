use super::{
    Error, Layout, Path, PathBuf, Settings, System, env, settings::load_settings, variable,
};

pub(super) fn orch(home: &Path) -> Result<PathBuf, Error> {
    Ok(env::current_dir()?
        .join(variable("ORCH_HOME").map_or_else(|| home.join(".orch"), PathBuf::from)))
}

fn clone_path(home: &Path, settings: &Settings) -> Result<PathBuf, Error> {
    let root = orch(home)?;
    let releases = root.join("releases").join(env!("CARGO_PKG_VERSION"));
    let repo = variable("ORCH_INSTALL_DIR")
        .or_else(|| variable("ORCH_REPO_PATH"))
        .or_else(|| settings.repo.clone())
        .filter(|s| !s.is_empty())
        .map_or_else(
            || releases.clone(),
            |p| {
                p.strip_prefix("~/")
                    .map_or_else(|| PathBuf::from(&p), |s| home.join(s))
            },
        );
    let legacy = home.join(".claude/ai-agent-orchestration");
    let absolute = env::current_dir()?.join(repo);
    if legacy.join("hooks/guard-bash.py").is_file()
        && absolute
            .canonicalize()
            .is_ok_and(|p| legacy.canonicalize().as_ref().ok() == Some(&p))
    {
        return absolute_path(&releases);
    }
    absolute_path(&absolute)
}

fn absolute_path(absolute: &Path) -> Result<PathBuf, Error> {
    let parent = absolute
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| Error::Refused("no accessible parent for clone".into()))?;
    Ok(parent.canonicalize()?.join(
        absolute
            .strip_prefix(parent)
            .map_err(|_| Error::Refused("invalid clone path".into()))?,
    ))
}

pub(super) fn layout(home: PathBuf, settings: &Settings) -> Result<Layout, Error> {
    let repo = clone_path(&home, settings)?;
    let system = platform(env::consts::OS)?;
    let codex =
        variable("CODEX_HOME").map_or_else(|| Ok(home.join(".codex")), std::path::absolute)?;
    Ok(Layout {
        executable: super::service_home::executable()?,
        orch: orch(&home)?,
        claude_config: super::herdr_hook::claude_config()?,
        home,
        repo,
        codex,
        system,
    })
}

pub(crate) fn repo_path() -> Result<PathBuf, Error> {
    let home = super::required_home()?;
    clone_path(&home, &load_settings(&home, false)?)
}

fn platform(os: &str) -> Result<System, Error> {
    match os {
        "macos" => Ok(System::Mac),
        "linux" => Ok(System::Linux),
        _ => Err(Error::Refused(format!(
            "unsupported platform: {os}. Setup supports macOS and Linux"
        ))),
    }
}

#[test]
fn unsupported_platform() {
    assert!(
        platform("Plan9")
            .unwrap_err()
            .to_string()
            .contains("unsupported platform: Plan9")
    );
}

pub(crate) fn backup_path(layout: &Layout) -> PathBuf {
    layout.orch.join(format!(
        "setup/backups/{}",
        jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S-%f")
    ))
}

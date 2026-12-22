use super::{Error, Layout, Path, PathBuf, Settings, System, env, read, variable};

fn config_path(dir: &Path) -> Result<PathBuf, Error> {
    let Some(path) = variable("ORCH_CONFIG") else {
        return Ok(dir.join("settings.toml"));
    };
    let absolute = env::current_dir()?.join(path);
    if !absolute.is_file() {
        return Err(Error::Refused(format!(
            "ORCH_CONFIG is not a regular file: {}",
            absolute.display()
        )));
    }
    Ok(absolute)
}

fn load_settings(home: &Path, links_only: bool) -> Result<Settings, Error> {
    let dir = home.join(".claude");
    let root = orch(home)?;
    let dest = config_path(&root)?;
    let path = super::relocate::input(&dir.join("orchestration.toml"), &dest, &root)?;
    if path.is_symlink() && !path.try_exists()? {
        return Err(Error::Refused(format!(
            "dangling settings link: {}",
            path.display()
        )));
    }
    if !path.try_exists()? {
        let mut settings = Settings::parse(path, "")?;
        let old = dir.join("orchestration.env");
        if !super::relocate::complete(&root)? && old.is_file() {
            settings.convert(home, &old, &read(&old)?, migration_variable)?;
            super::migration::locate(&mut settings)?;
        }
        return Ok(settings);
    }
    let result = Settings::parse(dest, &read(&path)?);
    if links_only && result.is_err() {
        return Ok(Settings {
            path,
            ..Settings::default()
        });
    }
    result
}

pub(super) fn settings(
    home: &Path,
    adapter: Option<String>,
    links_only: bool,
) -> Result<Settings, Error> {
    let mut settings = load_settings(home, links_only)?;
    popup_overrides(&mut settings, variable)?;
    if !links_only && let Some(name) = adapter.or_else(|| variable("ORCH_ENV")) {
        settings.environment(&name)?;
    }
    if let Some(v) = variable("ORCH_WATCHERS_SERVICE") {
        settings.services = Some(v == "1");
    }
    if let Some(v) = variable("ORCH_LEGACY_MAP_REPO") {
        settings.families.legacy = !v.is_empty();
    }
    settings.placeholders.insert(
        "ORCH_EXECUTABLE".into(),
        env::current_exe()?.display().to_string(),
    );
    placeholder_overrides(&mut settings);
    Ok(settings)
}

pub(super) fn placeholder_overrides(settings: &mut Settings) {
    for key in [
        "ORCH_PATH",
        "ORCH_HERDR_BIN",
        "ORCH_HERDR_SOCKET",
        "ORCH_LEGACY_MAP_REPO",
        "ORCH_PR_AUTHOR",
    ] {
        if let Some(value) = variable(key) {
            settings.placeholders.insert(key.into(), value);
        }
    }
}

fn orch(home: &Path) -> Result<PathBuf, Error> {
    Ok(env::current_dir()?
        .join(variable("ORCH_HOME").map_or_else(|| home.join(".orch"), PathBuf::from)))
}

fn clone_path(home: &Path, settings: &Settings) -> Result<PathBuf, Error> {
    let root = orch(home)?;
    let repo = variable("ORCH_INSTALL_DIR")
        .or_else(|| variable("ORCH_REPO_PATH"))
        .or_else(|| settings.repo.clone())
        .filter(|s| !s.is_empty())
        .map_or_else(
            || root.join("releases").join(env!("CARGO_PKG_VERSION")),
            |p| {
                p.strip_prefix("~/")
                    .map_or_else(|| PathBuf::from(&p), |s| home.join(s))
            },
        );
    let absolute = env::current_dir()?.join(repo);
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
    let codex = variable("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from);
    Ok(Layout {
        executable: env::current_exe()?,
        orch: orch(&home)?,
        home,
        repo,
        codex,
        system,
    })
}

fn popup_overrides(
    settings: &mut Settings,
    read: impl Fn(&str) -> Option<String>,
) -> Result<(), Error> {
    for name in ["todo", "usage", "update", "quota"] {
        let env = format!("ORCH_HERDR_{}_POPUP", name.to_ascii_uppercase());
        match read(&env).as_deref() {
            Some("0") => {
                settings.disabled.insert(name);
            }
            Some("1") => {
                settings.disabled.remove(name);
            }
            None => (),
            _ => return Err(Error::Refused(format!("{env} must be 0 or 1"))),
        }
    }
    Ok(())
}

#[test]
fn popup_exports() {
    let mut settings = Settings::parse("file".into(), "herdr.todo_popup=false").unwrap();
    popup_overrides(&mut settings, |key| {
        Some(
            if key == "ORCH_HERDR_TODO_POPUP" {
                "1"
            } else {
                "0"
            }
            .into(),
        )
    })
    .unwrap();
    assert_eq!(
        settings.disabled,
        std::collections::BTreeSet::from(["update", "usage", "quota"])
    );
    popup_overrides(&mut settings, |_| Some("0".into())).unwrap();
    assert!(settings.disabled.contains("todo"));
    assert!(!settings.disabled.contains("settings"));
}
fn migration_variable(key: &str) -> Option<String> {
    if key.starts_with("ORCH_") {
        None
    } else {
        env::var(key).ok()
    }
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

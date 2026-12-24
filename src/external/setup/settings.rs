use super::{Error, Path, PathBuf, Settings, env, paths::orch, read, variable};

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

pub(super) fn load_settings(home: &Path, links_only: bool) -> Result<Settings, Error> {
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
    provider_overrides(&mut settings);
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
        super::service_home::executable()?.display().to_string(),
    );
    placeholder_overrides(&mut settings);
    watcher_defaults(home, &mut settings.placeholders);
    Ok(settings)
}

pub(super) fn provider_overrides(settings: &mut Settings) {
    if let Ok(value) = env::var("ORCH_PROVIDERS") {
        let enabled = |name| value.is_empty() || value.split(',').any(|p| p == name);
        settings.hooks = crate::domain::setup::HerdrHook::ALL
            .into_iter()
            .filter(|h| enabled(h.provider()))
            .collect();
    }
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

pub(super) fn watcher_defaults(
    home: &Path,
    values: &mut std::collections::BTreeMap<String, String>,
) {
    for (key, path) in [
        ("ORCH_HERDR_BIN", super::herdr_binary(home)),
        ("ORCH_HERDR_SOCKET", super::detect::herdr_socket(home)),
    ] {
        let value = values.entry(key.into()).or_default();
        if value.is_empty() {
            *value = path.display().to_string();
        }
    }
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

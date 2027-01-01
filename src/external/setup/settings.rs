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
        let mut settings = Settings::parse_at(path, "", home)?;
        let old = dir.join("orchestration.env");
        if !super::relocate::complete(&root)? && old.is_file() {
            settings.convert(home, &old, &read(&old)?, migration_variable)?;
            super::migration::locate(&mut settings)?;
        }
        return Ok(settings);
    }
    match parse_global(home, &path, dest) {
        Err(_) if links_only => Ok(Settings {
            path,
            ..Settings::default()
        }),
        result => result,
    }
}

pub(super) fn settings(
    home: &Path,
    adapter: Option<String>,
    links_only: bool,
) -> Result<Settings, Error> {
    let mut settings = load_settings(home, links_only)?;
    settings.overrides(integration_variable)?;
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

pub(super) fn integration_variable(key: &str) -> Option<String> {
    if key == "ORCH_PROVIDERS" {
        env::var(key).ok()
    } else {
        variable(key)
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

#[test]
fn popup_exports() {
    let mut settings = Settings::parse("file".into(), "herdr.todo_popup=false").unwrap();
    settings
        .overrides(|key| {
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
    let mut expected = std::collections::BTreeSet::from(["update", "usage", "quota"]);
    if cfg!(feature = "remote") {
        expected.insert("remote");
    }
    assert_eq!(settings.disabled, expected);
    settings.overrides(|_| Some("0".into())).unwrap();
    assert!(settings.disabled.contains("todo"));
    assert!(!settings.disabled.contains("settings"));
}
pub(super) fn migrated(layout: &super::Layout, text: &str) -> Result<String, Error> {
    let old = layout.claude().join("orchestration.toml");
    let dest = layout.orch.join("settings.toml");
    if super::relocate::input(&old, &dest, &layout.orch)? != old {
        return Ok(text.into());
    }
    let mut updated = installer_comments(text);
    for (source, target) in [
        ("heavy-slots", "state/slots"),
        ("coordinator/status", "status"),
        ("coordinator/user-todo", "state/todo/user-todo"),
        ("coordinator/questions", "state/questions"),
        (
            "coordinator/watchers/prod-context/closed",
            "state/watchers/closed",
        ),
    ] {
        updated = updated.replace(
            &format!("empty means ~/.claude/{source}"),
            &format!("empty means ~/.orch/{target}"),
        );
    }
    if updated.parse::<toml::Value>().ok() != text.parse::<toml::Value>().ok() {
        return Ok(text.into());
    }
    Ok(updated)
}

fn installer_comments(text: &str) -> String {
    text
        .replace(
            "# The clone install.sh keeps up to date and links into ~/.claude; empty means ~/.claude/ai-agent-orchestration",
            "# Optional local checkout for setup. Empty selects a versioned release.",
        )
        .replace(
            "# Env adapter install.sh runs without --env (a directory under env/)",
            "# Env adapter orch setup runs without --env",
        )
        .replace("# Env adapter install.sh runs without --env", "# Env adapter orch setup runs without --env")
        .replace("# install.sh links a Herdr plugin that opens the to-do view", "# orch setup links a Herdr plugin that opens the to-do view")
        .replace("# install.sh links the AI usage popup", "# orch setup links the AI usage popup")
        .replace("# install.sh links a Herdr plugin that opens a popup", "# orch setup links a Herdr plugin that opens a popup")
        .replace(
            "install.sh copies this file to",
            "orch setup copies this file to",
        )
        .replace(
            "# ~/.claude/orchestration.toml on the first run",
            "# ~/.orch/settings.toml on the first run",
        )
}

fn migration_variable(key: &str) -> Option<String> {
    if key.starts_with("ORCH_") {
        None
    } else {
        env::var(key).ok()
    }
}

fn parse_global(home: &Path, path: &Path, dest: PathBuf) -> Result<Settings, Error> {
    let text = read(path)?;
    let Some((updated, note)) = crate::domain::setup::config::global_legacy(&dest, &text)? else {
        return Settings::parse_at(dest, &text, home);
    };
    let mut settings = Settings::parse_at(dest, &updated, home)?;
    settings.notices.push(note);
    Ok(settings)
}

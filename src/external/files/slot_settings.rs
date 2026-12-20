//! Reads the slot settings from the kit's settings file and the exported variables.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::domain::slots::{Settings, SlotError, Values};

/// Returns the settings and the warning about a file that was not used.
pub(crate) fn load() -> Result<(Settings, Option<String>), SlotError> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let chosen = env::var_os("ORCH_CONFIG")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let exported = Values {
        max: exported("ORCH_HEAVY_SLOTS_MAX"),
        dir: exported("ORCH_HEAVY_SLOTS_DIR"),
        kill_grace: exported("ORCH_HEAVY_SLOTS_KILL_GRACE"),
        long_run: exported("ORCH_HEAVY_SLOTS_LONG_RUN"),
    };
    resolve(&home, chosen.as_deref(), exported)
}

fn exported(name: &str) -> Option<String> {
    env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

fn resolve(
    home: &Path,
    chosen: Option<&Path>,
    exported: Values,
) -> Result<(Settings, Option<String>), SlotError> {
    let default = home.join(".claude/orchestration.toml");
    let path = chosen.unwrap_or(&default);
    let failed = |problem| SlotError::Settings {
        path: path.to_owned(),
        problem,
    };
    if chosen.is_some() && !path.is_file() {
        return Err(failed("not a regular file".into()));
    }
    let (file, warning) = match read(path, home) {
        Ok(values) => (values, None),
        Err(problem) if exported.max.is_some() => {
            let warning = format!("{}; using defaults", failed(problem));
            (Values::default(), Some(warning))
        }
        Err(problem) => return Err(failed(problem)),
    };
    Ok((Settings::resolve(exported, file, home)?, warning))
}

fn read(path: &Path, home: &Path) -> Result<Values, String> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err("not a regular file".into()),
        Err(error) if error.kind() == ErrorKind::NotFound => return missing(path, home),
        Err(_) => return Err("parent directory not searchable".into()),
    }
    let text = fs::read_to_string(path).map_err(|error| match error.kind() {
        ErrorKind::PermissionDenied => "not readable".into(),
        _ => format!("cannot read: {error}"),
    })?;
    let mut tables: Table = text
        .parse()
        .map_err(|error: toml::de::Error| format!("invalid TOML: {}", error.message()))?;
    match tables.remove("heavy_slots") {
        None => Ok(Values::default()),
        Some(Value::Table(table)) => values(table, home),
        Some(_) => Err("heavy_slots: unknown key".into()),
    }
}

fn missing(path: &Path, home: &Path) -> Result<Values, String> {
    let old = home.join(".claude/orchestration.env");
    if path.is_symlink() {
        Err("not a regular file".into())
    } else if old.is_file() {
        Err(format!(
            "missing; run install.sh to convert {}",
            old.display()
        ))
    } else {
        Ok(Values::default())
    }
}

fn values(table: Table, home: &Path) -> Result<Values, String> {
    let mut values = Values::default();
    for (name, value) in table {
        match name.as_str() {
            "max" => values.max = Some(integer(&name, &value)?),
            "kill_grace" => values.kill_grace = Some(integer(&name, &value)?),
            "long_run" => values.long_run = Some(integer(&name, &value)?),
            "dir" => values.dir = Some(folder(&value, home)?),
            _ => return Err(format!("heavy_slots.{name}: unknown key")),
        }
    }
    Ok(values)
}

fn integer(name: &str, value: &Value) -> Result<String, String> {
    value
        .as_integer()
        .map(|number| number.to_string())
        .ok_or_else(|| format!("heavy_slots.{name}: must be an integer"))
}

fn folder(value: &Value, home: &Path) -> Result<String, String> {
    let text = value
        .as_str()
        .ok_or("heavy_slots.dir: must be a string")?
        .to_owned();
    Ok(match text.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            format!("{}{rest}", home.display())
        }
        _ => text,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use tempfile::TempDir;

    use super::*;

    struct Home(TempDir);

    impl Home {
        fn new() -> Self {
            let home = tempfile::tempdir().unwrap();
            fs::create_dir(home.path().join(".claude")).unwrap();
            Self(home)
        }

        fn file(&self) -> PathBuf {
            self.0.path().join(".claude/orchestration.toml")
        }

        fn with(text: &str) -> Self {
            let home = Self::new();
            fs::write(home.file(), text).unwrap();
            home
        }

        fn load(&self, max: Option<&str>) -> Result<(Settings, Option<String>), SlotError> {
            let exported = Values {
                max: max.map(Into::into),
                ..Values::default()
            };
            resolve(self.0.path(), None, exported)
        }

        fn assert_refused(&self, problem: &str) {
            let message = format!(
                "heavy-slot: cannot load {}: {problem}",
                self.file().display()
            );
            let error = self.load(None).unwrap_err();
            assert_eq!(error.exit_code(), 78);
            assert!(error.to_string().starts_with(&message), "{error}");
            let (settings, warning) = self.load(Some("8")).unwrap();
            assert_eq!(settings.max, 8);
            assert_eq!(settings.dir, self.0.path().join(".claude/heavy-slots"));
            let warning = warning.unwrap();
            assert!(warning.starts_with(&message), "{warning}");
            assert!(warning.ends_with("; using defaults"), "{warning}");
        }
    }

    #[test]
    fn file_sets_values() {
        let home = Home::with("[pr]\nother = 1\n[heavy_slots]\nmax = 3\ndir = \"~/slots\"\n");
        let (settings, warning) = home.load(None).unwrap();
        assert_eq!(settings.max, 3);
        assert_eq!(settings.dir, home.0.path().join("slots"));
        assert_eq!(warning, None);
    }

    #[test]
    fn missing_file_means_defaults() {
        assert_eq!(Home::new().load(None).unwrap().0.max, 4);
    }

    #[test]
    fn unusable_file_is_refused_or_warned_about() {
        Home::with("[heavy_slots]\ndir = \"/x\"\nif then\n").assert_refused("invalid TOML: ");
        Home::with("[heavy_slots]\nmaximum = 3\n")
            .assert_refused("heavy_slots.maximum: unknown key");
        Home::with("[heavy_slots]\nmax = \"3\"\n")
            .assert_refused("heavy_slots.max: must be an integer");

        let unreadable = Home::with("");
        fs::set_permissions(unreadable.file(), PermissionsExt::from_mode(0o000)).unwrap();
        unreadable.assert_refused("not readable");

        let folder = Home::new();
        fs::create_dir(folder.file()).unwrap();
        folder.assert_refused("not a regular file");

        let dangling = Home::new();
        symlink("nowhere", dangling.file()).unwrap();
        dangling.assert_refused("not a regular file");

        let old = Home::new();
        fs::write(old.0.path().join(".claude/orchestration.env"), "").unwrap();
        old.assert_refused("missing; run install.sh to convert ");
    }

    #[test]
    fn unsearchable_parent_is_not_a_missing_file() {
        let home = Home::new();
        let claude = home.0.path().join(".claude");
        fs::set_permissions(&claude, PermissionsExt::from_mode(0o000)).unwrap();
        let error = home.load(None).unwrap_err();
        fs::set_permissions(&claude, PermissionsExt::from_mode(0o700)).unwrap();
        assert!(
            error
                .to_string()
                .ends_with("parent directory not searchable")
        );
    }

    #[test]
    fn chosen_file_must_exist_even_with_an_exported_cap() {
        let home = Home::new();
        let exported = Values {
            max: Some("8".into()),
            ..Values::default()
        };
        let chosen = home.0.path().join("absent.toml");
        let error = resolve(home.0.path(), Some(&chosen), exported).unwrap_err();
        assert_eq!(error.exit_code(), 78);
        assert!(
            error
                .to_string()
                .ends_with("absent.toml: not a regular file")
        );
    }
}

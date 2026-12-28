//! Reads the slot settings from the kit's settings file and the exported variables.

use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

use crate::domain::slots::{Settings, SlotError, Values};

/// Returns the settings and the warning about a file that was not used.
pub(crate) fn load() -> Result<(Settings, Option<String>), SlotError> {
    let paths = crate::paths::Paths::from_env().map_err(|err| SlotError::Settings {
        path: PathBuf::from("HOME"),
        problem: err.to_string(),
    })?;
    let chosen = env::var_os("ORCH_CONFIG")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    let exported = Values {
        max: exported("ORCH_HEAVY_SLOTS_MAX"),
        dir: exported("ORCH_HEAVY_SLOTS_DIR"),
        kill_grace: exported("ORCH_HEAVY_SLOTS_KILL_GRACE"),
        long_run: exported("ORCH_HEAVY_SLOTS_LONG_RUN"),
    };
    resolve(
        paths.claude.home(),
        &paths.config(),
        chosen.is_some(),
        &paths.slot_dir(),
        exported,
    )
}

fn exported(name: &str) -> Option<String> {
    env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

fn resolve(
    home: &Path,
    path: &Path,
    explicit: bool,
    default_dir: &Path,
    exported: Values,
) -> Result<(Settings, Option<String>), SlotError> {
    let failed = |problem| SlotError::Settings {
        path: path.to_owned(),
        problem,
    };
    if explicit && !path.is_file() {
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
    Ok((Settings::resolve(exported, file, default_dir)?, warning))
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
            "missing; run orch setup to convert {}",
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
mod tests;

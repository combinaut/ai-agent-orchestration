#[cfg(test)]
pub(crate) use checkout::layers;
mod checkout;
pub(crate) use checkout::repository;
mod feed;
pub(crate) use feed::COORDINATOR_REQUIRED;
pub(crate) mod popup;
use super::paths::Paths;
use crate::domain::settings::{self, Error, Layer, Result, Values};
use std::{
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

struct Files {
    home: String,
    config: PathBuf,
    quota: PathBuf,
}

impl Files {
    fn select(args: &[String]) -> Result<Self> {
        let paths = Paths::for_settings().map_err(|e| Error(e.to_string()))?;
        let config = match args {
            [] => default_file(&paths)?,
            [file] if !file.starts_with('-') && Path::new(file).is_file() => PathBuf::from(file),
            _ => {
                return Err(Error(format!(
                    "print: expected no argument or one existing settings file, got {}",
                    args.join(" ")
                )));
            }
        };
        Ok(Self {
            home: paths.claude.home().display().to_string(),
            config,
            quota: paths.quota(),
        })
    }

    fn global(&self, warnings: &mut Vec<String>) -> Result<Layer> {
        let text = if self.config.exists() {
            read(&self.config)?
        } else {
            String::new()
        };
        Layer::parse(
            self.config.display().to_string(),
            &text,
            &self.home,
            warnings,
        )
    }
}

fn default_file(paths: &Paths) -> Result<PathBuf> {
    if env::var_os("ORCH_CONFIG").is_none_or(|v| v.is_empty()) {
        let path = paths.config();
        let old = paths.claude.root().join("orchestration.env");
        if !path.exists() && old.is_file() {
            return Err(Error(format!(
                "{} is not read any more. Run orch setup to convert it.",
                old.display()
            )));
        }
        return Ok(path);
    }
    let path = &paths.config();
    if !path.is_file() {
        return Err(Error(format!(
            "ORCH_CONFIG is not a regular file: {}",
            path.display()
        )));
    }
    Ok(path.into())
}

fn read(path: &Path) -> Result<String> {
    let label = path.display();
    let bytes = fs::read(path).map_err(|e| {
        let message = e.to_string();
        let reason = message.split(" (os error").next().unwrap_or(&message);
        let number = e.raw_os_error().unwrap_or_default();
        Error(format!(
            "{label}: cannot read: [Errno {number}] {reason}: '{label}'"
        ))
    })?;
    let text = String::from_utf8(bytes).map_err(|e| {
        let problem = e.utf8_error();
        let start = problem.valid_up_to();
        let byte = e.as_bytes()[start];
        let reason = match problem.error_len() {
            None => "unexpected end of data",
            Some(_) if (0xc2..=0xf4).contains(&byte) => "invalid continuation byte",
            _ => "invalid start byte",
        };
        let end = start + problem.error_len().unwrap_or(e.as_bytes().len() - start) - 1;
        let at = if end == start {
            format!("byte 0x{byte:02x} in position {start}")
        } else {
            format!("bytes in position {start}-{end}")
        };
        Error(format!(
            "{label}: cannot read: 'utf-8' codec can't decode {at}: {reason}"
        ))
    })?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn exports() -> Values {
    settings::exports(|name| env::var(name).ok())
}

pub(crate) fn global(args: &[String], warnings: &mut Vec<String>) -> Result<String> {
    let files = Files::select(args)?;
    let env = exports();
    settings::check_exports(&env)?;
    let file = files.global(warnings)?;
    let state = fs::read_to_string(files.quota).unwrap_or_default();
    let now = SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_secs_f64();
    settings::print(&files.home, &env, &file, &state, now, warnings)
}

pub(crate) fn one_line(message: &str) -> String {
    let mut line = String::new();
    for ch in message.chars() {
        match ch {
            '\n' => line.push_str("\\n"),
            '\r' => line.push_str("\\r"),
            '\t' => line.push_str("\\t"),
            c if c.is_ascii_control() => {
                let _ = write!(line, "\\x{:02x}", u32::from(c));
            }
            _ => line.push(ch),
        }
    }
    line
}

pub(crate) fn name_format() -> crate::domain::agents::name_format::NameFormat {
    resolved()
        .and_then(|values| crate::domain::agents::name_format::NameFormat::settings(&values))
        .unwrap_or_default()
}

pub(crate) fn resolved() -> Result<Values> {
    let files = Files::select(&[])?;
    let env = exports();
    settings::check_exports(&env)?;
    let layer = files.global(&mut vec![])?;
    settings::resolved(&files.home, &env, &layer, &mut vec![])
}
pub(crate) fn values() -> Result<Values> {
    Ok(with_path()?.0)
}

pub(crate) fn with_path() -> Result<(Values, PathBuf, bool)> {
    let files = Files::select(&[])?;
    let env = exports();
    settings::check_exports(&env)?;
    let mut warnings = vec![];
    let file = files.global(&mut warnings)?;
    Ok((
        settings::normalized(&files.home, &env, &file, &mut warnings)?,
        files.config,
        settings::automatic_providers(&env, &file),
    ))
}

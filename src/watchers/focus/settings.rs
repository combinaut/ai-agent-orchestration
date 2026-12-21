use super::{Error, Path, Result, watch};
use regex::RegexBuilder;
pub(super) fn settings(cwd: Option<&str>) -> Result<(Option<regex::Regex>, String)> {
    let mut pattern = String::new();
    let mut except = String::new();
    if let Some(root) = cwd.and_then(|s| Path::new(s).ancestors().find(|p| p.join(".git").exists()))
    {
        (pattern, except) = files(root)?;
    }
    let pattern = std::env::var("ORCH_FOCUS_PATTERN").unwrap_or(pattern);
    let regex = if pattern.is_empty() {
        None
    } else {
        Some(
            RegexBuilder::new(&pattern)
                .case_insensitive(true)
                .build()
                .map_err(|e| Error::Invalid(e.to_string()))?,
        )
    };
    Ok((
        regex,
        std::env::var("ORCH_FOCUS_ARCHITECT").unwrap_or(except),
    ))
}
fn files(root: &Path) -> Result<(String, String)> {
    let mut pattern = String::new();
    let mut except = String::new();
    for file in [".orchestration.toml", ".orchestration.local.toml"] {
        let path = root.join(file);
        if !path.try_exists()? {
            continue;
        }
        let data: toml::Table = toml::from_str(&watch::read(&path, 1024 * 1024)?)
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let Some(focus) = data.get("focus") else {
            continue;
        };
        pattern = focus
            .get("pattern")
            .and_then(toml::Value::as_str)
            .unwrap_or(&pattern)
            .into();
        except = focus
            .get("architect")
            .and_then(toml::Value::as_str)
            .unwrap_or(&except)
            .into();
    }
    Ok((pattern, except))
}

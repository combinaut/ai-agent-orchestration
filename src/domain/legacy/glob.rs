use regex::RegexSet;
use serde_json::Value;
pub(super) struct Globs(RegexSet);

impl Globs {
    pub(super) fn matches(&self, path: &str) -> bool {
        self.0.is_match(path)
    }
    pub(super) fn parse(value: Option<&Value>, key: &str) -> Result<Self, String> {
        let required = key == "paths";
        if value.is_none() && !required {
            return Ok(Self(RegexSet::empty()));
        }
        let paths = value
            .and_then(Value::as_array)
            .filter(|a| !required || !a.is_empty())
            .and_then(|a| {
                a.iter()
                    .map(|v| v.as_str().filter(|s| !s.is_empty()))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| {
                format!(
                    "{key} must be a {}list of non-empty strings",
                    if required { "non-empty " } else { "" }
                )
            })?;
        Self::new(paths.into_iter(), key)
    }
    pub(super) fn new<'a>(paths: impl Iterator<Item = &'a str>, key: &str) -> Result<Self, String> {
        let patterns = paths
            .map(|p| compile(p).map_err(|e| format!("{key}: {e}")))
            .collect::<Result<Vec<_>, _>>()?;
        RegexSet::new(patterns).map(Self).map_err(|e| e.to_string())
    }
}

fn compile(path: &str) -> Result<String, String> {
    let mut pattern = String::from(r"\A");
    let mut group = false;
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' if chars.next_if_eq(&'*').is_some() => {
                pattern.push_str(chars.next_if_eq(&'/').map_or(".*", |_| "(?:.*/)?"));
            }
            '*' => pattern.push_str("[^/]*"),
            '?' => pattern.push_str("[^/]"),
            '{' if group => return Err(format!("bad brace group in '{path}'")),
            '{' => {
                group = true;
                pattern.push_str("(?:");
            }
            '}' if group => {
                group = false;
                pattern.push(')');
            }
            ',' if group => pattern.push('|'),
            _ => pattern.push_str(&regex::escape(&c.to_string())),
        }
    }
    if group {
        return Err(format!("bad brace group in '{path}'"));
    }
    if path.ends_with('/') {
        pattern.push_str(".*");
    }
    pattern.push_str(r"\z");
    Ok(pattern)
}

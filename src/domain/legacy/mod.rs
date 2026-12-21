mod glob;
use glob::Globs;
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{message}")]
    Process { code: u8, message: String },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Settings(#[from] crate::SettingsError),
}
pub(crate) type Result<T> = std::result::Result<T, Error>;

struct Rule {
    kind: String,
    paths: Globs,
    exclude: Globs,
    pattern: Option<Regex>,
}
impl Rule {
    fn parse(n: usize, value: &Value) -> Result<Self> {
        let kind = value["kind"].as_str().unwrap_or_default();
        if !Regex::new("^[A-Za-z][A-Za-z0-9_-]*$").is_ok_and(|r| r.is_match(kind)) {
            let got = match value.get("kind") {
                None | Some(Value::Null) => "None".into(),
                Some(Value::String(s)) => format!("'{s}'"),
                Some(v) => v.to_string(),
            };
            return Err(Error::Invalid(format!(
                "legacy.rules[{n}]: kind must be a word (letters, digits, _ or -), got {got}"
            )));
        }
        Self::build(kind, value)
            .map_err(|e| Error::Invalid(format!("legacy.rules[{n}] ({kind}): {e}")))
    }
    fn build(kind: &str, v: &Value) -> std::result::Result<Self, String> {
        if let Some(extra) = v
            .as_object()
            .into_iter()
            .flat_map(|o| o.keys())
            .find(|k| !matches!(k.as_str(), "kind" | "pattern" | "paths" | "exclude"))
        {
            return Err(format!("unknown key '{extra}'"));
        }
        let pattern = match &v["pattern"] {
            Value::Null => None,
            Value::String(p) if !p.is_empty() && !p.contains('\0') => {
                Some(Regex::new(p).map_err(|e| format!("pattern is not a valid rg regex: {e}"))?)
            }
            _ => return Err("pattern must be a non-empty string".into()),
        };
        Ok(Self {
            kind: kind.into(),
            pattern,
            paths: Globs::parse(v.get("paths"), "paths")?,
            exclude: Globs::parse(v.get("exclude"), "exclude")?,
        })
    }
}

pub(crate) struct Rules {
    rules: Vec<Rule>,
    exempt: Globs,
}
impl Rules {
    pub(crate) fn parse(raw: &str, exempt: &str) -> Result<Option<Self>> {
        if raw.is_empty() {
            return Ok(None);
        }
        let parsed: Value = serde_json::from_str(raw)
            .map_err(|e| Error::Invalid(format!("ORCH_LEGACY_RULES is not JSON: {e}")))?;
        let entries = parsed
            .as_array()
            .filter(|a| a.iter().all(Value::is_object))
            .ok_or_else(|| {
                Error::Invalid(
                    "legacy.rules must be a non-empty array of tables ([[legacy.rules]])".into(),
                )
            })?;
        if entries.is_empty() {
            return Ok(None);
        }
        if entries.len() > 64 {
            return Err(Error::Invalid(format!(
                "legacy.rules has {} rules; at most 64",
                entries.len()
            )));
        }
        let exempt =
            Globs::new(exempt.split_whitespace(), "legacy.exempt").map_err(Error::Invalid)?;
        let rules = entries
            .iter()
            .enumerate()
            .map(|(i, v)| Rule::parse(i + 1, v))
            .collect::<Result<_>>()?;
        Ok(Some(Self { rules, exempt }))
    }
    pub(crate) fn select(&self, path: &str) -> Selection<'_> {
        if self.exempt.matches(path) {
            return Selection(vec![]);
        }
        Selection(
            self.rules
                .iter()
                .filter(|r| r.paths.matches(path) && !r.exclude.matches(path))
                .collect(),
        )
    }
}
pub(crate) struct Selection<'a>(Vec<&'a Rule>);
impl<'a> Selection<'a> {
    pub(crate) fn empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn classify(&self, line: &str) -> Option<&'a str> {
        let end = line
            .char_indices()
            .nth(2000)
            .map_or(line.len(), |(end, _)| end);
        self.0
            .iter()
            .find(|rule| {
                rule.pattern
                    .as_ref()
                    .is_none_or(|p| p.is_match(&line[..end]))
            })
            .map(|r| r.kind.as_str())
    }
    pub(crate) fn kinds(&self, bytes: &[u8]) -> BTreeSet<&'a str> {
        let Ok(text) = str::from_utf8(bytes) else {
            return BTreeSet::new();
        };
        if text.contains('\0') {
            return BTreeSet::new();
        }
        if text.is_empty() {
            return self.classify("").into_iter().collect();
        }
        text.split_terminator('\n')
            .filter_map(|line| self.classify(line))
            .collect()
    }
}
pub(crate) mod diff;
#[cfg(test)]
mod tests;

use serde::Deserialize;
use serde_json::Value;

use super::manifest::{Manifest, Script};
use super::{Error, Result};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Sha(String);

impl Sha {
    pub(crate) fn parse(field: &str, value: &str) -> Result<Self> {
        if lower_hex(value, 40) {
            Ok(Self(value.into()))
        } else {
            Err(Error::Sha(field.into(), value.into()))
        }
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(super) fn lower_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[derive(Debug, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Runtime {
    Claude,
    Codex,
    Agy,
}

#[derive(PartialEq, Eq)]
pub(super) struct PullRequest(String);

fn name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

pub(super) fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

impl TryFrom<String> for PullRequest {
    type Error = Error;
    fn try_from(url: String) -> Result<Self> {
        let rest = url.strip_prefix("https://github.com/").ok_or(Error::Pr)?;
        let mut parts = rest.split('/');
        if !parts.next().is_some_and(name)
            || !parts.next().is_some_and(name)
            || parts.next() != Some("pull")
            || !parts.next().is_some_and(digits)
            || parts.next().is_some()
        {
            return Err(Error::Pr);
        }
        Ok(Self(url))
    }
}

impl PullRequest {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(crate) struct Record {
    pub(crate) head: Sha,
    pub(crate) base: Sha,
    pub(super) findings: usize,
    pub(super) validators: Vec<String>,
    pub(super) script: Option<Script>,
}

impl Record {
    pub(crate) fn parse(text: &str) -> Result<Self> {
        let mut data: Value = serde_json::from_str(text)?;
        let fields = data.as_object().ok_or(Error::Object)?;
        for name in ["head", "base", "findings", "validator_ids"] {
            if !fields.contains_key(name) {
                return Err(Error::MissingField(name.into()));
            }
        }
        let head = Sha::parse("head", data["head"].as_str().unwrap_or_default())?;
        let base = Sha::parse("base", data["base"].as_str().unwrap_or_default())?;
        let findings = serde_json::from_value(data["findings"].take()).map_err(|_| Error::Count)?;
        let validators: Vec<String> =
            serde_json::from_value(data["validator_ids"].take()).map_err(|_| Error::Ids)?;
        if findings > 0 && validators.is_empty() {
            return Err(Error::NoValidator(findings));
        }
        if head == base {
            return Err(Error::EmptyDiff);
        }
        let script = if data["tool"] == "orch-sweep" {
            let manifest: Manifest = serde_path_to_error::deserialize(data)
                .map_err(|e| Error::Schema(e.path().to_string(), e.inner().to_string()))?;
            Some(manifest.validate(&head, &validators, findings)?)
        } else {
            None
        };
        Ok(Self {
            head,
            base,
            findings,
            validators,
            script,
        })
    }
}

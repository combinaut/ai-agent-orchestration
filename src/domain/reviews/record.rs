use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer};
use serde_json::{Number, Value};
use unicode_general_category::{GeneralCategory, get_general_category};

use super::{Error, Result};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Sha(String);

impl Sha {
    pub(crate) fn parse(field: &str, value: &str) -> Result<Self> {
        if lower_hex(value, 40) {
            Ok(Self(value.into()))
        } else {
            Err(Error::Invalid(format!(
                "{field} '{value}' is not a full 40-character SHA"
            )))
        }
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

fn lower_hex(value: &str, len: usize) -> bool {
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

#[derive(Debug, Deserialize, PartialEq, Eq, Hash, Clone, Copy)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum Verdict {
    ConfirmedNew,
    ConfirmedRegressed,
    DisputedDrop,
    RespectDrop,
    AlreadyFixed,
    AllowedPlanned,
    Preexisting,
    False,
    NotWorthIt,
}

impl Verdict {
    fn kept(self) -> bool {
        matches!(
            self,
            Self::ConfirmedNew | Self::ConfirmedRegressed | Self::DisputedDrop
        )
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Class {
    Fix,
    Nit,
}

#[derive(Debug, Deserialize, PartialEq, Eq, Hash)]
pub(super) struct Identity {
    file: String,
    line: u64,
    category: String,
    summary: String,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub(super) struct Decision {
    verdict: Verdict,
    class: Class,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct Finding {
    id: String,
    #[serde(flatten)]
    identity: Identity,
    verdict: Verdict,
    class: Class,
    #[serde(default, deserialize_with = "present_string")]
    reason: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    dispute: Option<String>,
}

fn present_string<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct File {
    path: String,
    lines: Option<u64>,
}
#[derive(Deserialize)]
struct Slice {
    name: Option<Value>,
    lines: u64,
    files: Vec<File>,
}

fn check_plan(plan: &[Slice], count: usize) -> Result<()> {
    if plan.is_empty() || plan.len() != count {
        return Err("plan must contain one entry per slice".into());
    }
    let mut paths = HashSet::new();
    for slice in plan {
        let binary = slice.name.as_ref().and_then(Value::as_str) == Some("binary");
        let mut lines = 0_u64;
        for file in &slice.files {
            if !paths.insert(&file.path) {
                return Err(Error::Invalid(format!("duplicate path {}", file.path)));
            }
            if binary != file.lines.is_none() {
                return Err("binary files belong only in the binary slice".into());
            }
            lines = lines
                .checked_add(file.lines.unwrap_or_default())
                .ok_or("slice line count overflow")?;
        }
        if slice.files.is_empty() || lines != slice.lines {
            return Err("slice needs files with matching line totals".into());
        }
        if lines > 400 && slice.files.len() > 1 {
            return Err("only a single file may exceed 400 lines".into());
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct Tree {
    head: String,
    status: String,
    diff: String,
    cached: String,
    untracked: HashMap<String, Value>,
    untracked_hash: String,
}

impl Tree {
    fn clean(&self, head: &Sha) -> bool {
        const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        self.head == head.as_str()
            && self.status == EMPTY
            && self.diff == EMPTY
            && self.cached == EMPTY
            && self.untracked.is_empty()
            && self.untracked_hash
                == "44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a"
    }
}

#[derive(Deserialize)]
struct Manifest {
    clean: bool,
    mode: String,
    slices: usize,
    sweep_agents: usize,
    validators: usize,
    verdicts: HashMap<Verdict, usize>,
    version: Number,
    run_nonce: String,
    pr: String,
    runtime: Runtime,
    model: String,
    kind: String,
    tree: Tree,
    plan: Vec<Slice>,
    pr_text: Number,
    sweep_agent_ids: Vec<String>,
    items: Vec<Finding>,
    dropped: Vec<Finding>,
    open_fix: usize,
    deviation: Value,
}

pub(super) struct Script {
    pub nonce: String,
    pub pr: String,
    pub runtime: Runtime,
    pub agents: Vec<String>,
    pub entries: HashMap<String, (Identity, Decision)>,
}

fn pr_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let mut parts = rest.split('/');
    let name =
        |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "._-".contains(c));
    parts.next().is_some_and(name)
        && parts.next().is_some_and(name)
        && parts.next() == Some("pull")
        && parts.next().is_some_and(|number| {
            !number.is_empty()
                && number
                    .chars()
                    .all(|c| get_general_category(c) == GeneralCategory::DecimalNumber)
        })
        && parts.next().is_none()
}

fn distinct(ids: &[String], count: usize) -> bool {
    ids.len() == count
        && ids.iter().all(|id| !id.is_empty())
        && ids.iter().collect::<HashSet<_>>().len() == count
}

impl Manifest {
    fn validate(self, head: &Sha, validators: &[String], count: usize) -> Result<Script> {
        if self.version.as_f64() != Some(1.0)
            || self.kind != "full"
            || self.mode != "agents"
            || self.pr_text.as_f64() != Some(1.0)
            || !self.deviation.is_null()
        {
            return Err("expected full v1 agents sweep with pr_text 1 and null deviation".into());
        }
        if !self.clean || !self.tree.clean(head) {
            return Err("expected clean tree at head".into());
        }
        if !lower_hex(&self.run_nonce, 32) {
            return Err("invalid run_nonce".into());
        }
        if !pr_url(&self.pr) {
            return Err("invalid GitHub PR URL".into());
        }
        if self.model.is_empty() {
            return Err("missing agent model".into());
        }
        check_plan(&self.plan, self.slices)?;
        if self.sweep_agents != 2 * self.slices + 1
            || !distinct(&self.sweep_agent_ids, self.sweep_agents)
        {
            return Err("expected two distinct agents per slice plus one for PR text".into());
        }
        let agents: HashSet<_> = self.sweep_agent_ids.iter().collect();
        if !distinct(validators, self.validators) || validators.iter().any(|id| agents.contains(id))
        {
            return Err("expected distinct validators separate from sweep agents".into());
        }
        if self.items.len() + self.dropped.len() != count {
            return Err("finding count differs from items and dropped".into());
        }
        let mut entries = HashMap::new();
        let mut totals = self.verdicts;
        let mut open = 0;
        for (kept, group) in [(true, self.items), (false, self.dropped)] {
            for f in group {
                if f.id.is_empty()
                    || f.identity.file.is_empty()
                    || f.identity.category.is_empty()
                    || f.identity.summary.is_empty()
                {
                    return Err("empty finding id, file, category or summary".into());
                }
                if let Some(reference) = f.dispute {
                    if !reference.split_once('/').is_some_and(|(comment, id)| {
                        !comment.is_empty()
                            && comment.bytes().all(|b| b.is_ascii_digit())
                            && !id.is_empty()
                            && !id.contains([':', '\n'])
                    }) {
                        return Err("invalid dispute reference".into());
                    }
                } else if kept && f.class == Class::Fix {
                    open += 1;
                }
                if kept != f.verdict.kept() {
                    return Err("finding in wrong verdict group".into());
                }
                let remaining = totals.entry(f.verdict).or_default();
                *remaining = remaining.checked_sub(1).ok_or("verdict count too low")?;
                let decision = Decision {
                    verdict: f.verdict,
                    class: f.class,
                    reason: f.reason,
                };
                if entries.insert(f.id, (f.identity, decision)).is_some() {
                    return Err("duplicate finding id".into());
                }
            }
        }
        if totals.values().any(|&n| n != 0) {
            return Err("verdict count too high".into());
        }
        if open != self.open_fix {
            return Err("open_fix differs from undisputed fixes".into());
        }
        Ok(Script {
            nonce: self.run_nonce,
            pr: self.pr,
            runtime: self.runtime,
            agents: self.sweep_agent_ids,
            entries,
        })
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
        let data: Value = serde_json::from_str(text)?;
        let fields = data.as_object().ok_or("the record must be a JSON object")?;
        for name in ["head", "base", "findings", "validator_ids"] {
            if !fields.contains_key(name) {
                return Err(Error::Invalid(format!("missing field {name}")));
            }
        }
        let head = Sha::parse("head", data["head"].as_str().unwrap_or_default())?;
        let base = Sha::parse("base", data["base"].as_str().unwrap_or_default())?;
        let findings = serde_json::from_value(data["findings"].clone())
            .map_err(|_| "findings must be a non-negative integer")?;
        let validators: Vec<String> = serde_json::from_value(data["validator_ids"].clone())
            .map_err(|_| "validator_ids must be a list of strings")?;
        if findings > 0 && validators.is_empty() {
            return Err(Error::Invalid(format!(
                "{findings} findings and no validator id"
            )));
        }
        if head == base {
            return Err("head equals base; the sweep covered an empty diff".into());
        }
        let script = if data["tool"] == "orch-sweep" {
            let manifest: Manifest = serde_path_to_error::deserialize(data)
                .map_err(|e| Error::Invalid(e.to_string()))?;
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

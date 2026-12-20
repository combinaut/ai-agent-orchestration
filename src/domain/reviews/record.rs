use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer};
use serde_json::{Number, Value};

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

use super::plan::{Slice, check_plan};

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
    pub pr: PullRequest,
    pub runtime: Runtime,
    pub agents: Vec<String>,
    pub entries: Entries,
}

#[derive(PartialEq, Eq)]
pub(super) struct PullRequest(String);

fn name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn digits(s: &str) -> bool {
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

fn distinct(ids: &[String], count: usize) -> bool {
    ids.len() == count
        && ids.iter().all(|id| !id.is_empty())
        && ids.iter().collect::<HashSet<_>>().len() == count
}

impl Manifest {
    fn validate(self, head: &Sha, validators: &[String], count: usize) -> Result<Script> {
        self.check_header(head)?;
        let pr = PullRequest::try_from(self.pr)?;
        if self.model.is_empty() {
            return Err(Error::Model);
        }
        check_plan(&self.plan, self.slices)?;
        check_agents(
            self.sweep_agents,
            self.slices,
            &self.sweep_agent_ids,
            validators,
            self.validators,
        )?;
        let entries = Self::findings(
            self.items,
            self.dropped,
            self.verdicts,
            self.open_fix,
            count,
        )?;
        Ok(Script {
            nonce: self.run_nonce,
            pr,
            runtime: self.runtime,
            agents: self.sweep_agent_ids,
            entries,
        })
    }

    fn check_header(&self, head: &Sha) -> Result<()> {
        if self.version.as_u64() != Some(1) {
            return Err(Error::Version);
        }
        if self.kind != "full" {
            return Err(Error::Kind);
        }
        if self.mode != "agents" {
            return Err(Error::Mode);
        }
        if self.pr_text.as_u64() != Some(1) {
            return Err(Error::PrText);
        }
        if !self.deviation.is_null() {
            return Err(Error::Deviation);
        }
        if !self.clean || !self.tree.clean(head) {
            return Err(Error::DirtyTree);
        }
        if !lower_hex(&self.run_nonce, 32) {
            return Err(Error::Nonce);
        }
        Ok(())
    }

    fn findings(
        items: Vec<Finding>,
        dropped: Vec<Finding>,
        totals: HashMap<Verdict, usize>,
        open_fix: usize,
        count: usize,
    ) -> Result<Entries> {
        if items.len() + dropped.len() != count {
            return Err(Error::FindingCount(count, items.len(), dropped.len()));
        }
        let mut entries = HashMap::new();
        let mut held = HashMap::new();

        let mut open = 0;
        let kept = items.into_iter().map(|f| (true, f));
        let removed = dropped.into_iter().map(|f| (false, f));
        for (kept, f) in kept.chain(removed) {
            f.validate(kept)?;
            if kept && f.dispute.is_none() && f.class == Class::Fix {
                open += 1;
            }
            let actual = held.entry(f.verdict).or_insert(0);
            *actual += 1;
            f.check_count(*actual, totals.get(&f.verdict).copied().unwrap_or(0))?;
            let decision = Decision {
                verdict: f.verdict,
                class: f.class,
                reason: f.reason,
            };
            insert_finding(&mut entries, f.id, f.identity, decision)?;
        }
        check_totals(totals, &held)?;
        if open != open_fix {
            return Err(Error::OpenFix(open_fix, open));
        }
        Ok(entries)
    }
}

fn insert_finding(
    entries: &mut Entries,
    id: String,
    identity: Identity,
    decision: Decision,
) -> Result<()> {
    use std::collections::hash_map::Entry;
    match entries.entry(id) {
        Entry::Vacant(slot) => {
            slot.insert((identity, decision));
            Ok(())
        }
        Entry::Occupied(slot) => Err(Error::DuplicateFinding(slot.key().clone())),
    }
}

fn check_totals(totals: HashMap<Verdict, usize>, held: &HashMap<Verdict, usize>) -> Result<()> {
    for (verdict, declared) in totals {
        let actual = held.get(&verdict).copied().unwrap_or(0);
        if actual < declared {
            return Err(Error::TooMany(format!("{verdict:?}"), declared, actual));
        }
    }
    Ok(())
}

fn check_agents(
    count: usize,
    slices: usize,
    ids: &[String],
    validators: &[String],
    expected: usize,
) -> Result<()> {
    if count != 2 * slices + 1 || !distinct(ids, count) {
        return Err(Error::Agents);
    }
    let agents: HashSet<_> = ids.iter().collect();
    if !distinct(validators, expected) || validators.iter().any(|id| agents.contains(id)) {
        return Err(Error::Validators);
    }
    Ok(())
}

impl Finding {
    fn check_count(&self, actual: usize, declared: usize) -> Result<()> {
        if actual > declared {
            return Err(Error::TooFew(
                self.id.clone(),
                format!("{:?}", self.verdict),
                actual,
                declared,
            ));
        }
        Ok(())
    }

    fn validate(&self, kept: bool) -> Result<()> {
        if self.id.is_empty()
            || self.identity.file.is_empty()
            || self.identity.category.is_empty()
            || self.identity.summary.is_empty()
        {
            return Err(Error::EmptyFinding);
        }
        self.check_dispute()?;
        if kept != self.verdict.kept() {
            return Err(Error::Group(self.id.clone()));
        }
        Ok(())
    }
    fn check_dispute(&self) -> Result<()> {
        let Some(reference) = &self.dispute else {
            return Ok(());
        };
        let (comment, id) = reference.split_once('/').ok_or(Error::Dispute)?;
        if !digits(comment) || id.is_empty() || id.contains([':', '\n']) {
            return Err(Error::Dispute);
        }
        Ok(())
    }
}

type Entries = HashMap<String, (Identity, Decision)>;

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

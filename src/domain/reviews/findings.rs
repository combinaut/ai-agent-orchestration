use std::collections::HashMap;

use serde::{Deserialize, Deserializer};

use super::record::digits;
use super::{Error, Result};

#[derive(Debug, Deserialize, PartialEq, Eq, Hash, Clone, Copy)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum Verdict {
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
pub(super) struct Finding {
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

pub(super) fn findings(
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

pub(super) type Entries = HashMap<String, (Identity, Decision)>;
pub(super) fn valid_history(value: &serde_json::Value) -> bool {
    serde_json::from_value::<Finding>(value.clone())
        .is_ok_and(|f| f.validate(f.verdict.kept()).is_ok())
}

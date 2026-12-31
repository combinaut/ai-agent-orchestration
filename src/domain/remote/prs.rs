mod types;

use crate::domain::{
    remote::todo::{MAX_OWNER, clean_text, stable_id},
    reviews::{Sha, gate::Pr},
};
pub(crate) use types::{PrGate, PrItem, PrState, PrsStatus, RawPr};

pub(crate) const MAX_PRS: usize = 64;
pub(crate) const MAX_PR_TITLE: usize = 160;
pub(crate) const MAX_BRANCH: usize = 80;
pub(crate) const MAX_CHECK_NAME: usize = 64;
pub(crate) const MAX_FAILURES: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrsSnapshot {
    pub rev: u64,
    pub captured_utc: u64,
    pub status: PrsStatus,
    pub items: Vec<PrItem>,
    pub omitted: usize,
}

pub(crate) fn parse_pr_key(key: &str) -> Option<Pr> {
    let (repo, num) = key.rsplit_once('#')?;
    Pr::parse(&format!("https://github.com/{repo}/pull/{num}")).ok()
}

pub(crate) fn project(
    raw: &[RawPr],
    now_utc: u64,
    stale_utc: Option<u64>,
) -> Result<PrsSnapshot, String> {
    let mut items = Vec::with_capacity(raw.len());
    for entry in raw {
        items.push(project_one(entry)?);
    }
    items.sort_by(|a, b| {
        a.state
            .cmp(&b.state)
            .then_with(|| a.repo.cmp(&b.repo))
            .then_with(|| a.number.cmp(&b.number))
    });
    let omitted = items.len().saturating_sub(MAX_PRS);
    items.truncate(MAX_PRS);
    let status = match stale_utc {
        Some(last_ok_utc) => PrsStatus::Stale { last_ok_utc },
        None => PrsStatus::Live,
    };
    Ok(PrsSnapshot {
        rev: 0,
        captured_utc: now_utc,
        status,
        items,
        omitted,
    })
}

fn project_one(entry: &RawPr) -> Result<PrItem, String> {
    let url = format!("https://github.com/{}/pull/{}", entry.repo, entry.number);
    let pr = Pr::parse(&url).map_err(|_| format!("invalid PR key '{}'", entry.repo))?;
    let canonical_url = format!("https://github.com/{}/pull/{}", pr.repo, pr.number);
    let key = format!("{}#{}", pr.repo, pr.number);
    let title = clean_text(entry.title.trim(), MAX_PR_TITLE);
    let owner = entry.owner.as_deref().map_or_else(String::new, safe_owner);
    let base = clean_text(entry.base.trim(), MAX_BRANCH);
    let head_short = Sha::parse("head", entry.head.trim())
        .ok()
        .map_or_else(String::new, |sha| sha.as_str()[..8].to_owned());
    let failures = entry
        .failures
        .iter()
        .map(|name| clean_text(name.trim(), MAX_CHECK_NAME))
        .filter(|name| !name.is_empty())
        .take(MAX_FAILURES)
        .collect();
    Ok(PrItem {
        id: stable_id("pr", &key),
        repo: pr.repo,
        number: pr.number,
        url: canonical_url,
        title: if title.is_empty() {
            format!("PR #{}", pr.number)
        } else {
            title
        },
        owner,
        base,
        head_short,
        state: classify(&entry.kinds),
        failures,
        gate: entry.gate,
    })
}

fn safe_owner(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with("~/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return String::new();
    }
    clean_text(trimmed, MAX_OWNER)
}

fn classify(kinds: &[String]) -> PrState {
    let has = |name: &str| kinds.iter().any(|k| k == name);
    if has("RED") {
        PrState::ChecksFailing
    } else if has("CHANGES") {
        PrState::ChangesRequested
    } else if has("THREADS") {
        PrState::UnresolvedThreads
    } else if has("APPROVED-OLDHEAD") {
        PrState::ApprovedOldHead
    } else if has("APPROVED") || has("APPROVED-STACKED") {
        PrState::Approved
    } else {
        PrState::InReview
    }
}

pub(crate) fn unavailable(since_utc: u64) -> PrsSnapshot {
    PrsSnapshot {
        rev: 0,
        captured_utc: since_utc,
        status: PrsStatus::Unavailable { since_utc },
        items: Vec::new(),
        omitted: 0,
    }
}

pub(crate) fn unconfigured(now_utc: u64) -> PrsSnapshot {
    PrsSnapshot {
        rev: 0,
        captured_utc: now_utc,
        status: PrsStatus::Unconfigured,
        items: Vec::new(),
        omitted: 0,
    }
}

#[cfg(test)]
pub(crate) fn empty(now_utc: u64) -> PrsSnapshot {
    PrsSnapshot {
        status: PrsStatus::Live,
        ..unavailable(now_utc)
    }
}

pub(crate) fn mark_stale(prev: &PrsSnapshot, now_utc: u64) -> PrsSnapshot {
    let last_ok_utc = match prev.status {
        PrsStatus::Live => prev.captured_utc,
        PrsStatus::Stale { last_ok_utc } => last_ok_utc,
        PrsStatus::Unavailable { since_utc } => return unavailable(since_utc),
        PrsStatus::Unconfigured => return unconfigured(now_utc),
    };
    let mut copy = prev.clone();
    copy.captured_utc = now_utc;
    copy.status = PrsStatus::Stale { last_ok_utc };
    copy
}

impl PrsSnapshot {
    pub(crate) fn total_count(&self) -> usize {
        self.items.len() + self.omitted
    }

    pub(crate) fn is_stale(&self) -> bool {
        !matches!(self.status, PrsStatus::Live | PrsStatus::Unconfigured)
    }

    pub(crate) fn same_view(&self, other: &Self) -> bool {
        self.captured_utc / 60 == other.captured_utc / 60
            && self.status == other.status
            && self.items == other.items
            && self.omitted == other.omitted
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod tests;
mod usage;

use super::{Error, Result};
use crate::domain::settings::Values;
use bigdecimal::{BigDecimal, num_bigint::BigInt};
use serde_json::Value;
use std::sync::LazyLock;
use usage::Usage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    WaitSlot,
    Boundary,
    Handoff,
    WaitDone,
    CleanPoint,
    Ask,
    Reask,
    WaitReply,
    Invalid,
}

impl Decision {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::WaitSlot => "WAIT_SLOT",
            Self::Boundary => "HANDOFF_CALL_BOUNDARY",
            Self::Handoff => "HANDOFF",
            Self::WaitDone => "WAIT_DONE",
            Self::CleanPoint => "HANDOFF_CLEAN_POINT",
            Self::Ask => "ASK",
            Self::Reask => "REASK_WHEN_IDLE",
            Self::WaitReply => "WAIT_REPLY",
            Self::Invalid => "ASK_VALID_REPLY",
        }
    }
}

pub(crate) struct Policy {
    soft: BigInt,
    hard: BigInt,
    timeout: f64,
    percentage: BigDecimal,
}
impl TryFrom<&Values> for Policy {
    type Error = Error;
    fn try_from(v: &Values) -> Result<Self> {
        Ok(Self {
            soft: v["ORCH_WORKER_SOFT_TOKENS"]
                .parse()
                .map_err(|_| Error::Invalid("invalid soft threshold"))?,
            hard: v["ORCH_WORKER_HARD_TOKENS"]
                .parse()
                .map_err(|_| Error::Invalid("invalid hard threshold"))?,
            timeout: v["ORCH_WORKER_ASK_TIMEOUT_S"]
                .parse()
                .map_err(|_| Error::Invalid("invalid timeout"))?,
            percentage: decimal(&v["ORCH_RECYCLE_PCT"])
                .ok_or(Error::Invalid("invalid percentage"))?,
        })
    }
}

fn decimal(raw: &str) -> Option<BigDecimal> {
    raw.parse::<BigDecimal>()
        .ok()
        .filter(|v| v.fractional_digit_count().unsigned_abs() <= 1_048_576)
}

enum Answer {
    Now,
    Finish(BigInt),
    Missing,
    Invalid,
}
fn answer(text: &str) -> Answer {
    static FINISH: LazyLock<std::result::Result<regex::Regex, regex::Error>> =
        LazyLock::new(|| regex::Regex::new(r"(?i)^FINISH\s+([0-9]+)(k)?\s+\S.*$"));
    if text.is_empty() {
        return Answer::Missing;
    }
    let trimmed = text.trim();
    if trimmed
        .strip_suffix('.')
        .unwrap_or(trimmed)
        .eq_ignore_ascii_case("now")
    {
        return Answer::Now;
    }
    let Ok(pattern) = &*FINISH else {
        return Answer::Invalid;
    };
    let Some(found) = pattern.captures(trimmed) else {
        return Answer::Invalid;
    };
    let scale = if found.get(2).is_some() { 1000 } else { 1 };
    found[1]
        .parse::<BigInt>()
        .map_or(Answer::Invalid, |n| Answer::Finish(n * scale))
}

pub(crate) fn decide(policy: &Policy, input: &Value, cache: &Value) -> Decision {
    if input["slot"] == true {
        return Decision::WaitSlot;
    }
    let usage = Usage::new(policy, &input["value"], cache);
    if input["hard_pending"] == true || usage.stage(policy) == Some(usage::Stage::Hard) {
        return Decision::Boundary;
    }
    let reply = answer(input["answer"].as_str().unwrap_or_default());
    match reply {
        Answer::Now => Decision::Handoff,
        Answer::Finish(ref needed) if usage.fits(policy, needed) => Decision::WaitDone,
        Answer::Finish(_) => Decision::CleanPoint,
        Answer::Missing | Answer::Invalid => {
            waiting(input, policy.timeout, matches!(reply, Answer::Missing))
        }
    }
}

fn waiting(input: &Value, timeout: f64, missing: bool) -> Decision {
    let elapsed = input["elapsed"].as_f64().unwrap_or_default();
    if elapsed >= timeout {
        return if input["idle"] == true {
            Decision::Ask
        } else {
            Decision::Reask
        };
    }
    if !missing {
        return Decision::Invalid;
    }
    if input["pending"] == true || elapsed > 0.0 {
        Decision::WaitReply
    } else {
        Decision::Ask
    }
}

pub(crate) fn stage(policy: &Policy, reading: &Value, cache: &Value) -> Option<&'static str> {
    match Usage::new(policy, reading, cache).stage(policy)? {
        usage::Stage::Soft => Some("SOFT"),
        usage::Stage::Hard => Some("HARD"),
    }
}

use super::{BigDecimal, Policy, Value, decimal};

#[derive(PartialEq, Debug)]
pub(super) enum Stage {
    Soft,
    Hard,
}

pub(super) struct Usage {
    tokens: Option<u64>,
    remaining: Option<BigDecimal>,
    window: Option<u32>,
    hard: u32,
}

fn positive(v: &Value) -> Option<u32> {
    u32::try_from(v.as_u64()?).ok().filter(|n| *n > 0)
}

fn window(v: &Value, cache: &Value) -> Option<u32> {
    let active = &v["window"];
    if let Some(size) = positive(active) {
        return Some(size);
    }
    if let Some(s) = active
        .as_str()
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        && let Ok(size @ 1..) = s.parse::<u32>()
    {
        return Some(size);
    }
    let model = v["model"].as_str().filter(|s| s.starts_with("gpt-"))?;
    let mut found = None;
    for row in cache["models"].as_array()? {
        let size = positive(&row["context_window"])?;
        if row["slug"].as_str()? == model {
            found = Some(size);
        }
    }
    found
}

impl Usage {
    pub(super) fn new(policy: &Policy, value: &Value, cache: &Value) -> Self {
        let window = window(value, cache);
        let hard = window.map_or(policy.soft.max(policy.hard), |size| {
            policy.hard.min(size / 5 * 3 + size % 5 * 3 / 5)
        });
        let raw = &value["tokens"];
        let tokens = raw.as_u64().or_else(|| raw.as_str()?.parse().ok());
        let raw = &value["remaining"];
        let remaining = match raw {
            Value::Number(n) => decimal(n.as_str()),
            Value::String(s) => decimal(s),
            _ => None,
        };
        Self {
            tokens,
            remaining,
            window,
            hard,
        }
    }

    fn reached(&self, threshold: u32) -> bool {
        if let Some(tokens) = self.tokens {
            return tokens >= u64::from(threshold);
        }
        let (Some(window), Some(remaining)) = (self.window, &self.remaining) else {
            return false;
        };
        let size = BigDecimal::from(window);
        remaining * &size <= (size - BigDecimal::from(threshold)) * 100
    }

    pub(super) fn stage(&self, policy: &Policy) -> Option<Stage> {
        if self.reached(self.hard) {
            return Some(Stage::Hard);
        }
        let fallback = self.tokens.is_none()
            && self.window.is_none()
            && self
                .remaining
                .as_ref()
                .is_some_and(|pct| BigDecimal::from(100) - pct >= policy.percentage);
        (self.reached(policy.soft) || fallback).then_some(Stage::Soft)
    }

    pub(super) fn fits(&self, policy: &Policy, needed: u32) -> bool {
        let limit = self.hard.saturating_sub(needed);
        policy.soft < limit && !self.reached(limit)
    }
}

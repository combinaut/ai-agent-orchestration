use super::{BigDecimal, BigInt, Policy, Value, decimal};

#[derive(PartialEq, Debug)]
pub(super) enum Stage {
    Soft,
    Hard,
}

pub(super) struct Usage {
    tokens: Option<BigInt>,
    remaining: Option<BigDecimal>,
    window: Option<BigInt>,
    hard: BigInt,
}

fn positive(v: &Value) -> Option<BigInt> {
    let Value::Number(n) = v else { return None };
    n.as_str()
        .parse::<BigInt>()
        .ok()
        .filter(|n| n.sign() == bigdecimal::num_bigint::Sign::Plus)
}

fn window(v: &Value, cache: &Value) -> Option<BigInt> {
    let active = &v["window"];
    if let Some(size) = positive(active) {
        return Some(size);
    }
    if let Some(s) = active
        .as_str()
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        && let Ok(size) = s.parse::<BigInt>()
        && size.sign() == bigdecimal::num_bigint::Sign::Plus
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
        let hard = match &window {
            Some(size) => policy.hard.clone().min(size * 3 / 5),
            None => std::cmp::max(&policy.soft, &policy.hard).clone(),
        };
        let tokens = match &value["tokens"] {
            Value::Number(n) => n.as_str().parse().ok(),
            Value::String(s) => s.parse().ok(),
            _ => None,
        };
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

    fn reached(&self, threshold: &BigInt) -> bool {
        if let Some(tokens) = &self.tokens {
            return tokens >= threshold;
        }
        let (Some(window), Some(remaining)) = (&self.window, &self.remaining) else {
            return false;
        };
        let size = BigDecimal::from(window.clone());
        remaining * &size <= (size - BigDecimal::from(threshold.clone())) * 100
    }

    pub(super) fn stage(&self, policy: &Policy) -> Option<Stage> {
        if self.reached(&self.hard) {
            return Some(Stage::Hard);
        }
        let fallback = self.tokens.is_none()
            && self.window.is_none()
            && self
                .remaining
                .as_ref()
                .is_some_and(|pct| BigDecimal::from(100) - pct >= policy.percentage);
        (self.reached(&policy.soft) || fallback).then_some(Stage::Soft)
    }

    pub(super) fn fits(&self, policy: &Policy, needed: &BigInt) -> bool {
        let limit = &self.hard - needed;
        policy.soft < limit && !self.reached(&limit)
    }
}

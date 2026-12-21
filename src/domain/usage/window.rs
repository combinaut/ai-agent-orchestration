use super::FRESH;
use serde_json::Value;

pub(crate) fn epoch(v: &Value) -> Option<f64> {
    let value = match v.as_str() {
        Some(text) => text
            .parse::<jiff::Timestamp>()
            .ok()?
            .as_duration()
            .as_secs_f64(),
        None => v.as_f64()?,
    };
    (value > 0. && value < 253_402_300_799.).then_some(value)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Window {
    pub(crate) label: String,
    pub(crate) used: Option<f64>,
    pub(crate) reset: Option<f64>,
    pub(crate) duration: Option<f64>,
    pub(crate) observed: Option<f64>,
    pub(crate) bucket: Option<String>,
    pub(crate) group: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Pace {
    Unknown,
    Short,
    Tight,
    Good,
}

impl Window {
    pub(crate) fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            label: v["label"].as_str().filter(|s| !s.is_empty())?.into(),
            used: v["used"].as_f64().filter(|p| (0.0..=100.).contains(p)),
            reset: epoch(&v["reset"]),
            duration: v["duration"].as_f64().filter(|d| *d > 0.),
            observed: v["observed"]
                .as_f64()
                .filter(|t| (0.0..253_402_300_799.).contains(t)),
            bucket: v["bucket_id"].as_str().map(String::from),
            group: v["quota_group"].as_str().map(String::from),
        })
    }

    pub(crate) fn current(&self, now: f64) -> bool {
        self.used.is_some()
            && self.reset.is_none_or(|r| r > now)
            && self
                .observed
                .is_some_and(|t| (0.0..=FRESH).contains(&(now - t)))
    }

    pub(super) fn pace(&self, now: f64) -> (Pace, Option<f64>) {
        let (Some(used), Some(reset), Some(span), Some(at)) = (
            self.used,
            self.reset.filter(|r| *r > now),
            self.duration,
            self.observed,
        ) else {
            return (Pace::Unknown, None);
        };
        if used >= 100. {
            return (Pace::Short, Some(0.));
        }
        let elapsed = at - (reset - span);
        if elapsed <= 0. {
            return (Pace::Unknown, None);
        }
        if used == 0. {
            return (Pace::Good, None);
        }
        let rate = used / elapsed;
        let end = at + (100. - used) / rate;
        let pace = if end < reset {
            Pace::Short
        } else if (end - reset) * rate <= 10. {
            Pace::Tight
        } else {
            Pace::Good
        };
        (pace, Some((end - now).max(0.)))
    }
}

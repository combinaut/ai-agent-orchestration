use super::FRESH;
use jiff::Timestamp;
use serde_json::Value;

pub(super) const MAX_EPOCH: f64 = 253_402_300_799.;

pub(super) fn timestamp(text: &str) -> Option<Timestamp> {
    if let Ok(stamp) = text.parse() {
        return Some(stamp);
    }
    let offset = text.rfind(['+', '-'])?;
    let local = text[..offset].strip_suffix(' ')?;
    format!("{local}{}", &text[offset..]).parse().ok()
}

pub(crate) fn epoch(v: &Value) -> Option<f64> {
    let value = match v.as_str() {
        Some(text) => timestamp(text)?.as_duration().as_secs_f64(),
        None => v.as_f64()?,
    };
    (value > 0. && value < MAX_EPOCH).then_some(value)
}

#[derive(Clone, Debug, Default)]
/// One provider quota or spend window.
#[cfg_attr(feature = "remote", derive(serde::Deserialize))]
pub struct Window {
    /// Provider display name for this limit.
    pub label: String,
    /// Percentage consumed.
    pub used: Option<f64>,
    /// Reset time in Unix seconds.
    pub reset: Option<f64>,
    /// Window duration in seconds.
    pub duration: Option<f64>,
    /// Reading time in Unix seconds.
    pub observed: Option<f64>,
    /// Codex bucket identifier.
    #[cfg_attr(feature = "remote", serde(rename = "bucket_id"))]
    pub bucket: Option<String>,
    /// AGY quota group.
    #[cfg_attr(feature = "remote", serde(rename = "quota_group"))]
    pub group: Option<String>,
}

#[derive(Debug, PartialEq)]
/// Linear depletion relative to the reset time.
pub enum Pace {
    /// No usable projection.
    Unknown,
    /// Depletion before reset.
    Short,
    /// At most ten percent projected spare.
    Tight,
    /// More than ten percent projected spare.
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
                .filter(|t| (0.0..MAX_EPOCH).contains(t)),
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

    /// Whole percentage of the window passed in excess of usage.
    #[must_use]
    pub fn reserve(&self, now: f64) -> Option<f64> {
        if self.pace(now).0 == Pace::Unknown {
            return None;
        }
        let duration = self.duration?;
        let spare = (100. * (self.observed? - (self.reset? - duration)) / duration - self.used?)
            .round_ties_even();
        (spare > 0.).then_some(spare)
    }

    /// Pace and projected seconds to exhaustion.
    #[must_use]
    pub fn pace(&self, now: f64) -> (Pace, Option<f64>) {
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

use super::FRESH;
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Samples(Option<(Option<f64>, f64, f64)>);

impl Samples {
    pub(crate) fn record(&mut self, data: &Value, at: f64, now: f64) {
        if !(0.0..=FRESH).contains(&(now - at)) {
            return;
        }
        let Some(pct) = data["seven_day_pct"].as_f64() else {
            return;
        };
        let sample = Some((data["seven_day_resets_at"].as_f64(), pct, at));
        if sample > self.0 {
            self.0 = sample;
        }
    }

    pub(crate) fn weekly(&self, now: f64, tz: TimeZone) -> String {
        let Some((reset, pct, at)) = self.0 else {
            return "weekly: unknown".into();
        };
        let reading = format!("(reading {} old)", age(now - at));
        let pct = percent(pct);
        let Some(reset) = reset else {
            return format!("weekly: {pct}% {reading}");
        };
        let Ok(stamp) = SignedDuration::try_from_secs_f64(reset).and_then(Timestamp::from_duration)
        else {
            return "weekly: unknown".into();
        };
        let date = stamp
            .to_zoned_datetime(tz)
            .strftime("%Y-%m-%d %H:%M")
            .to_string();
        if reset <= now {
            return format!("weekly: unknown (window reset at {date})");
        }
        format!("weekly: {pct}% resets {date} {reading}")
    }
}

fn age(seconds: f64) -> String {
    let mins = (seconds / 60.).floor();
    if mins < 60. {
        return format!("{mins}m");
    }
    format!("{}h{:02}m", (mins / 60.).floor(), mins % 60.)
}

fn percent(n: f64) -> String {
    let sci = format!("{n:.5e}");
    let (digits, power) = sci.split_once('e').unwrap_or_default();
    let power = power.parse::<i32>().unwrap_or_default();
    if !(-4..6).contains(&power) {
        return format!(
            "{}e{power:+03}",
            digits.trim_end_matches('0').trim_end_matches('.')
        );
    }
    let precision = usize::try_from(5 - power).unwrap_or_default();
    let s = format!("{n:.precision$}");
    if precision == 0 {
        return s;
    }
    s.trim_end_matches('0').trim_end_matches('.').into()
}

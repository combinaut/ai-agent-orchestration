use super::{FIVE, Provider, Quota, WEEK, Window, window::Pace};
use crate::domain::settings::avoidance;
use serde_json::{Value, json};
use std::fmt::Write;

fn key_text(item: Option<&str>) -> String {
    let mut text = String::new();
    for ch in json!(item).to_string().chars() {
        if ch < '\u{7f}' {
            text.push(ch);
            continue;
        }
        escape(&mut text, ch);
    }
    text
}

fn escape(text: &mut String, ch: char) {
    for unit in ch.encode_utf16(&mut [0; 2]) {
        let _ = write!(text, "\\u{unit:04x}");
    }
}

pub(super) fn ready(state: &Value, key: &str, now: f64) -> bool {
    state["windows"]
        .get(key)
        .is_none_or(|w| w["remind_at"].as_f64().is_some_and(|t| t <= now))
}

fn quota(w: &Window, now: f64) -> bool {
    matches!(w.duration, Some(WEEK | FIVE)) && w.reset.is_some_and(|t| t > now) && w.current(now)
}

impl Quota {
    fn worker(&self, p: Provider, w: &Window) -> bool {
        if p != Provider::Gemini {
            return true;
        }
        match w.group.as_deref() {
            None => self.gemini,
            Some("Claude and GPT models") => self.other,
            _ => false,
        }
    }

    fn headroom(&self, p: Provider, now: f64) -> f64 {
        self.cache
            .limits(p)
            .iter()
            .filter(|w| quota(w, now) && self.worker(p, w))
            .filter_map(|w| w.used.map(|v| 100. - v))
            .min_by(f64::total_cmp)
            .unwrap_or_default()
    }

    fn suggest(&self, state: &Value, source: Provider, now: f64) -> Option<&'static str> {
        let mut best = None;
        let mut room = 0.;
        for &p in &self.enabled {
            if p == source || avoidance(state, p.name(), now).is_some() {
                continue;
            }
            let available = self.headroom(p, now);
            if available > room {
                room = available;
                best = Some(p.name());
            }
        }
        best
    }

    fn alert(&self, p: Provider, w: &Window, state: &Value, now: f64) -> Option<Value> {
        let left = 100. - w.used?;
        if !quota(w, now) || left >= 25. {
            return None;
        }
        let (Pace::Short, Some(remaining)) = w.pace(now) else {
            return None;
        };
        let reset = w.reset?;
        let key = format!(
            "[\"{}\", {:.0}, {}, {}, {reset:?}]",
            p.name(),
            w.duration?,
            key_text(w.bucket.as_deref()),
            key_text(w.group.as_deref())
        );
        if !ready(state, &key, now) {
            return None;
        }
        let suggestion = if self.worker(p, w) {
            self.suggest(state, p, now)
        } else {
            None
        };
        Some(
            json!({"key":key,"provider":p.name(),"suggestion":suggestion,"label":w.label,"reset":reset,"left":left,"remaining":remaining,"at":now}),
        )
    }

    pub(super) fn first(&self, state: &Value, now: f64) -> Option<Value> {
        Provider::ALL.into_iter().find_map(|p| {
            self.cache
                .limits(p)
                .iter()
                .find_map(|w| self.alert(p, w, state, now))
        })
    }
}

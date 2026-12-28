use super::{Provider, Rollouts, Window, codex, gemini, window::epoch};
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) claude: Vec<Window>,
    codex: Vec<Window>,
    gemini: Option<Vec<Window>>,
    probed: Option<f64>,
}

fn windows(v: &Value) -> Vec<Window> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Window::parse)
        .collect()
}

fn encode(w: &Window) -> Value {
    json!({"label":w.label,"used":w.used,"reset":w.reset,"duration":w.duration,"observed":w.observed,"bucket_id":w.bucket,"quota_group":w.group})
}

impl Cache {
    pub(crate) fn parse(data: &Value) -> Self {
        let limits = &data["limits"];
        Self {
            claude: windows(&limits["claude"]),
            codex: windows(&limits["codex"]),
            gemini: limits.get("gemini").map(windows),
            probed: epoch(&data["gemini_probed_at"]),
        }
    }
    pub(crate) fn limits(&self, p: Provider) -> &[Window] {
        match p {
            Provider::Claude => &self.claude,
            Provider::Codex => &self.codex,
            Provider::Gemini => self.gemini.as_deref().unwrap_or_default(),
        }
    }
    pub(crate) fn encode(&self) -> Value {
        let mut data = json!({"gemini_probed_at":self.probed,"limits":{}});
        for p in Provider::ALL {
            data["limits"][p.name()] = Value::Array(self.limits(p).iter().map(encode).collect());
        }
        data
    }
    pub(crate) fn due(&self, now: f64) -> bool {
        self.gemini.is_none()
            || self
                .probed
                .is_none_or(|t| !(0.0..300.).contains(&(now - t)))
    }
    pub(crate) fn gemini(&mut self, report: &Value, start: f64, now: f64) {
        self.probed = Some(start);
        if let Some(items) = gemini::parse(report, now) {
            self.gemini = Some(items);
        }
    }
    pub(crate) fn codex(
        &mut self,
        reply: Option<&Value>,
        now: f64,
        rollouts: impl FnOnce() -> Rollouts,
    ) {
        let live = reply.map(|v| codex::live(v, now));
        if live.as_ref().is_some_and(|items| {
            items.iter().any(|w| {
                w.label == super::WEEKLY
                    && w.bucket.is_none()
                    && w.current(now)
                    && w.reset.is_some()
            })
        }) {
            self.codex = live.unwrap_or_default();
            return;
        }
        let fallback = rollouts().limits();
        if let Some(items) = live {
            self.codex = codex::merge(fallback, items, now, true);
            return;
        }
        let merged = codex::merge(self.codex.clone(), fallback, now, false);
        if !merged.is_empty() {
            self.codex = merged;
        }
    }
}

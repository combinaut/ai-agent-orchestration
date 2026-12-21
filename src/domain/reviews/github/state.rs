use super::{Reply, Time};
use serde_json::{Value, json};

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite())
}
pub(crate) fn cooldown(data: &Value, now: f64) -> f64 {
    let delay = number(&data["until"]).unwrap_or_default() - now;
    if (0.0..=3605.).contains(&delay) {
        delay
    } else {
        0.
    }
}
pub(crate) struct State {
    pub data: Value,
    caller: &'static str,
    failures: u32,
    previous: f64,
}
impl State {
    pub(crate) fn load(mut data: Value, caller: &'static str, now: Time) -> Option<Self> {
        let map = data.as_object_mut()?;
        let until = map.entry("until").or_insert(json!(0));
        if number(until)? > now.wall + 3605. {
            *until = json!(0);
        }
        let failures = map.get("failures").map_or(Some(0), Value::as_u64)?;
        let previous = map.get("last_monotonic").map_or(Some(-3.), number)?;
        let callers = map.entry("callers").or_insert(json!({})).as_object_mut()?;
        let counter = callers
            .entry(caller)
            .or_insert(json!({"started":0,"limited":0}));
        counter["limited"].as_u64()?.checked_add(1)?;
        counter["started"] = json!(counter["started"].as_u64()?.checked_add(1)?);
        Some(Self {
            data,
            caller,
            failures: u32::try_from(failures.min(7)).ok()?,
            previous,
        })
    }
    pub(crate) fn spacing(&self, now: Time) -> f64 {
        if self.data["pending_start"] == true {
            return 3.;
        }
        let elapsed = now.mono - self.previous;
        let wall = number(&self.data["last_started"]).map_or(elapsed, |t| now.wall - t);
        (3. - elapsed.min(wall)).clamp(0., 3.)
    }
    pub(crate) fn pending(&mut self, now: Time) {
        self.data["pending_start"] = json!(true);
        self.data["last_started"] = json!(now.wall);
        self.data["last_monotonic"] = json!(now.mono);
        self.data["callers"][self.caller]["last_started"] = json!(now.wall);
    }
    pub(crate) fn finish(
        &mut self,
        start: Time,
        now: Time,
        reply: &mut Reply,
        base: f64,
        jitter: f64,
    ) {
        self.data["pending_start"] = json!(false);
        self.data["last_started"] = json!(start.wall);
        self.data["last_monotonic"] = json!(start.mono);
        let delay = reply.classify(now.wall);
        if reply.limited {
            let failures = (self.failures + 1).min(7);
            let fallback = (base * f64::from(1u32 << (failures - 1))).min(3600.);
            self.data["until"] = json!(now.wall + delay.unwrap_or(fallback) + jitter);
            self.data["failures"] = json!(failures);
            let count = &mut self.data["callers"][self.caller]["limited"];
            *count = json!(count.as_u64().unwrap_or_default() + 1);
        } else if reply.code == 0 {
            self.data["until"] = json!(0);
            self.data["failures"] = json!(0);
        }
    }
}

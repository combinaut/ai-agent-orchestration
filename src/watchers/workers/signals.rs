use super::{BTreeSet, Paths, Result, Roster, watch};
use crate::domain::agents::signals;
use serde_json::Value;
use watch::roster::field;

#[derive(Default)]
pub(super) struct Signals {
    pub events: Vec<(String, String, String)>,
    pub done: Vec<(String, String)>,
    pub wakes: Vec<String>,
    pub asking: BTreeSet<String>,
    pub suppressed: BTreeSet<String>,
}
pub(super) fn collect(paths: &Paths, roster: &Roster, now: i64) -> Result<Signals> {
    let dir = paths.claude.root().join("coordinator/worker-signals");
    let mut out = Signals::default();
    if !roster.owners_known {
        return Ok(out);
    }
    let time = std::time::Duration::from_secs(now.unsigned_abs()).as_secs_f64();
    for path in &watch::batch(&dir, "json")? {
        let record: Value = serde_json::from_str(&watch::read(
            path,
            crate::domain::agents::signals::RECORD_BYTES,
        )?)?;
        let answered = path.with_extension("answer").try_exists()?;
        out.observe(&record, roster, time, answered);
    }
    Ok(out)
}
impl Signals {
    fn observe(&mut self, v: &Value, roster: &Roster, now: f64, answered: bool) {
        let pane = field(v, "pane");
        let live = roster.rows.iter().any(|r| {
            r.pane == pane
                && v["workspace"] == r.workspace
                && r.owner.as_deref().is_some_and(|o| v["owner"] == o)
        });
        if v["kind"] == "question" {
            if live
                && v["resume_answer"].is_string()
                && (answered || v["cleanup"] == true)
                && v["deadline"].as_f64().is_some_and(|d| d > now)
            {
                self.wakes.push(field(v, "id"));
            }
            if live
                && !answered
                && v["deadline"].as_f64().is_some_and(|d| d > now)
                && v["cleanup"] != true
            {
                self.asking.insert(pane);
                self.add(v, signals::line(v));
            }
            return;
        }
        if live && v["kind"] == "done" {
            self.done.push((pane.clone(), field(v, "id")));
        }
        let age = now - v["at"].as_f64().unwrap_or_default();
        if live
            && (v["kind"] == "done" || (v["kind"] == "heartbeat" && (0.0..=300.0).contains(&age)))
        {
            self.suppressed.insert(pane);
        }
        self.completions(v, now);
    }
    fn completions(&mut self, v: &Value, now: f64) {
        for done in v["done_events"].as_array().into_iter().flatten().take(200) {
            if done["at"].as_f64().is_some_and(|at| now - at <= 3600.) {
                self.add(done, done_line(done));
            }
        }
    }
    fn add(&mut self, v: &Value, line: String) {
        let id = field(v, "id");
        if signals::validate(&id).is_err() || signals::worker(v).is_err() {
            return;
        }
        self.events.push((
            format!("signal:{id}:{}", field(v, "event"))
                .trim_end_matches(':')
                .to_owned(),
            field(v, "owner"),
            line,
        ));
    }
}
fn done_line(v: &Value) -> String {
    let keys = ["owner", "id", "workspace", "outcome", "report", "summary"];
    let payload = keys.map(|key| format!("{key}={}", field(v, key))).join(" ");
    let mut line = format!("WORKER DONE {} {payload}", field(v, "pane"));
    if let Some(source) = v["recovered_from"].as_str() {
        line.push_str(" recovered_from=");
        line.push_str(source);
    }
    line
}
pub(super) fn wakes(
    old: &super::State,
    data: &Signals,
    next: &mut super::State,
    alerts: &mut Vec<super::Alert>,
) {
    for id in &data.wakes {
        let key = format!("wake:{id}");
        if !old.active.contains_key(&key) {
            alerts.push(super::Alert {
                text: id.clone(),
                reason: "wake".into(),
                owner: None,
            });
        }
        next.active.insert(key, String::new());
    }
}

pub(super) fn resumed(
    r: &super::Agent,
    s: &Signals,
    old: &super::State,
    next: &mut super::State,
) -> bool {
    let Some((_, id)) = s.done.iter().find(|(pane, _)| pane == &r.pane) else {
        return false;
    };
    let idle = format!("idle_done:{id}");
    let resumed = format!("resumed:{id}");
    let seen = old.active.contains_key(&idle);
    if seen || matches!(r.status.as_str(), "idle" | "done") {
        next.active.insert(idle, String::new());
    }
    if old.active.contains_key(&resumed) || (seen && r.status == "working") {
        next.active.insert(resumed, String::new());
        return true;
    }
    false
}
pub(super) fn preserve(old: &super::State, next: &mut super::State) {
    for (key, v) in &old.active {
        if ["idle_done:", "resumed:", "signal:", "wake:", "review:"]
            .iter()
            .any(|p| key.starts_with(p))
        {
            next.active.insert(key.clone(), v.clone());
        }
    }
}

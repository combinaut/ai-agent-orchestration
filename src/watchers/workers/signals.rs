use super::{BTreeSet, Paths, Result, Roster, watch};
use crate::domain::agents::signals;
use serde_json::Value;
use watch::roster::field;

#[derive(Default)]
pub(super) struct Signals {
    pub events: Vec<(String, String, String)>,
    pub wakes: Vec<String>,
    pub suppressed: BTreeSet<String>,
}
pub(super) fn collect(paths: &Paths, roster: &Roster, now: i64) -> Result<Signals> {
    let dir = paths.claude.root().join("coordinator/worker-signals");
    let mut out = Signals::default();
    if !roster.owners_known {
        return Ok(out);
    }
    let time = std::time::Duration::from_secs(now.unsigned_abs()).as_secs_f64();
    for path in watch::files(&dir)?
        .iter()
        .filter(|p| p.extension().is_some_and(|s| s == "json"))
    {
        let record: Value = serde_json::from_str(&watch::read(path, 1024 * 1024)?)?;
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
                self.add(v, signals::line(v));
            }
            return;
        }
        let age = now - v["at"].as_f64().unwrap_or_default();
        if live
            && (v["kind"] == "done" || (v["kind"] == "heartbeat" && (0.0..=300.0).contains(&age)))
        {
            self.suppressed.insert(pane);
        }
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
            format!("signal:{id}:{}", field(v, "event")),
            field(v, "owner"),
            line,
        ));
    }
}
fn done_line(v: &Value) -> String {
    let keys = ["owner", "id", "workspace", "outcome", "report", "summary"];
    let payload = keys.map(|key| format!("{key}={}", field(v, key))).join(" ");
    format!("WORKER DONE {} {payload}", field(v, "pane"))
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

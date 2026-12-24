use super::{Options, Value, text};
pub(crate) struct Activity {
    changed: f64,
    status: &'static str,
    seen: bool,
    completion: Option<u64>,
}
impl Activity {
    pub(crate) fn new(now: f64) -> Self {
        Self {
            changed: now,
            status: "unknown",
            seen: false,
            completion: None,
        }
    }
    fn change(&mut self, status: &'static str, now: f64) {
        self.status = status;
        self.changed = now;
    }
    fn observe(&mut self, a: &Value, now: f64, o: &Options) {
        let current = text(a, "agent_status");
        let seq = a["completion_seq"].as_u64();
        let completed = seq.is_some_and(|n| n != 0) && seq != self.completion;
        self.completion = seq;
        if completed && matches!(current, "idle" | "done") {
            self.change("done", now);
            self.seen = false;
        }
        match current {
            "working" => {
                self.change("working", now);
                self.seen = false;
            }
            "blocked" => self.status = "blocked",
            "idle" | "unknown" if self.status == "blocked" && o.on("hold_question") => (),
            "idle" if self.status == "working" => {
                if now - self.changed >= o.seconds("grace") {
                    self.change("done", now);
                }
            }
            _ if self.status == "done" => (),
            "done" => self.change("done", now),
            "idle" => self.status = "idle",
            _ => self.status = "unknown",
        }
    }
    pub(crate) fn update(&mut self, a: &Value, now: f64, o: &Options) -> &'static str {
        self.observe(a, now, o);
        let elapsed = now - self.changed;
        if self.status == "done" {
            self.seen |= a["focused"] == true;
            if !self.seen && elapsed < o.seconds("hold_done") {
                return "done";
            }
        } else if self.status != "idle" {
            return self.status;
        }
        if elapsed < o.seconds("fresh") {
            "fresh"
        } else if elapsed >= o.seconds("stale") {
            "stale"
        } else {
            "idle"
        }
    }
}
#[test]
fn lifecycle() {
    let mut state = Activity::new(0.);
    let g = super::Groups::default();
    let o = Options::new(&g, "Text");
    for (time, status, focus, want) in [
        (1., "working", false, "working"),
        (2., "idle", false, "working"),
        (4., "idle", false, "done"),
        (42., "idle", false, "done"),
        (45., "idle", true, "fresh"),
        (2000., "idle", false, "idle"),
        (40000., "idle", false, "stale"),
        (40001., "blocked", false, "blocked"),
        (40002., "idle", false, "blocked"),
    ] {
        let a = serde_json::json!({"agent_status":status,"focused":focus});
        assert_eq!(state.update(&a, time, &o), want);
    }
}

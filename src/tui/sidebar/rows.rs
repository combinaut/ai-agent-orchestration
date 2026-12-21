use super::{Groups, HashMap, Options, Value, icons, json, labels::Label, text};
pub(super) struct Info<'a> {
    pub a: &'a Value,
    pub owner: &'a str,
    pub status: &'a str,
    pub now: f64,
    pub first: bool,
    pub gap: bool,
    pub last: bool,
    pub tab: &'a str,
    pub pane: &'a str,
}
pub(super) fn icons(row: &Value) -> Value {
    Value::Object(
        row.as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("_icon"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
    )
}
fn mark(status: &str, now: f64, o: &Options) -> String {
    if !o.on("marks") {
        return String::new();
    }
    let step = if o.on("animate") {
        std::time::Duration::from_secs_f64(now).as_millis() / 200 % 10
    } else {
        0
    };
    match status {
        "done" => "✓",
        "blocked" => "?",
        "unknown" => "◌",
        "working" => ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]
            [usize::try_from(step).unwrap_or_default()],
        _ => "○",
    }
    .into()
}
impl Info<'_> {
    fn title(&self, workspace: &str, worker: bool, o: &Options) -> String {
        let label = Label {
            agent: self.a,
            tab: self.tab,
            pane: self.pane,
            workspace,
            worker,
        }
        .render(o);
        let prefix = match (worker, self.last) {
            (false, _) => "\u{200b}",
            (true, true) => "└─ ",
            (true, false) => "├─ ",
        };
        let mark = mark(self.status, self.now, o);
        let full = format!(
            "{prefix}{}",
            [mark, label]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        );
        if full.chars().count() > 80 {
            return format!("{}…", full.chars().take(79).collect::<String>());
        }
        full
    }
    pub(super) fn tokens(&self, g: &Groups, o: &Options, names: &HashMap<&str, &str>) -> Value {
        let id = text(self.a, "workspace_id");
        let vendor = text(self.a, "agent");
        let worker = self.owner != id || text(&self.a["tokens"], "role") == "worker";
        let fallback = icons::title(if vendor.is_empty() { "Agent" } else { vendor });
        let workspace = names
            .get(id)
            .copied()
            .filter(|v| *v != id)
            .unwrap_or(&fallback);
        let title = self.title(workspace, worker, o);
        let faded = worker && matches!(self.status, "fresh" | "idle" | "stale");
        let key = if faded {
            format!("side_{}_icon", self.status)
        } else {
            "side_icon".into()
        };
        let icon = icons::icon(vendor, o.choice("icons"));
        let header = names
            .get(self.owner)
            .copied()
            .unwrap_or(self.owner)
            .chars()
            .take(80)
            .collect::<String>();
        json!({
        "side_gap":(self.gap&&o.on("gap")).then_some("⠀"),
        "side_group":(self.first&&o.on("headers")).then_some(header),
        "side_band":o.on("bands").then(||icons::stripe(g.band(self.owner),worker)),
        (key):(!icon.is_empty()).then_some(icon),
        (format!("side_{}",self.status)):title
        })
    }
}

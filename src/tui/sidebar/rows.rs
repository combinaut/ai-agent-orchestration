use super::{Groups, HashMap, Options, Value, icons, json, labels::Label, text};
pub(super) struct Info<'a> {
    pub a: &'a Value,
    pub owner: &'a str,
    pub status: &'a str,
    pub now: f64,
    pub first: bool,
    pub gap: bool,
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
pub(super) fn mark(status: &str, now: f64, o: &Options) -> String {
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
        _ => "",
    }
    .into()
}
impl Info<'_> {
    pub(super) fn worker(&self) -> bool {
        self.owner != text(self.a, "workspace_id") || text(&self.a["tokens"], "role") == "worker"
    }
    pub(super) fn label(&self, names: &HashMap<&str, &str>, o: &Options) -> String {
        let id = text(self.a, "workspace_id");
        let vendor = text(self.a, "agent");
        let fallback = icons::title(if vendor.is_empty() { "Agent" } else { vendor });
        let workspace = names
            .get(id)
            .copied()
            .filter(|v| *v != id)
            .unwrap_or(&fallback);
        Label {
            agent: self.a,
            tab: self.tab,
            pane: self.pane,
            workspace,
            worker: self.worker(),
        }
        .render(o)
    }
    fn title(&self, label: &str, o: &Options) -> String {
        let worker = self.worker();
        let prefix = if worker { "" } else { "\u{200b}" };
        let mark = mark(self.status, self.now, o);
        let full = format!(
            "{prefix}{}",
            [mark.as_str(), label]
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
        let vendor = text(self.a, "agent");
        let worker = self.worker();
        let title = self.title(&self.label(names, o), o);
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
        let band = o
            .on("bands")
            .then(|| icons::stripe(g.band(self.owner), worker));
        let band_key = if worker {
            "side_band_worker"
        } else {
            "side_band"
        };
        json!({
        "side_gap":(worker && self.gap && o.on("gap")).then_some("⠀"),
        "side_group":(self.first&&o.on("headers")).then_some(header),
        (band_key):band,
        (key):(!icon.is_empty()).then_some(icon),
        (format!("side_{}",self.status)):title
        })
    }
}

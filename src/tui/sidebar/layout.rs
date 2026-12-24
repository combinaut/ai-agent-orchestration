use super::{
    Options,
    icons::{glyph, stripe, title},
};
use crate::domain::agents::{SWATCHES, family::FAMILIES};
use std::io;
mod config;
pub(crate) use config::{render, strip};
const STATES: [(&str, &str); 7] = [
    ("working", "#c78b1f"),
    ("done", "#4c9a5a"),
    ("blocked", "#de8d39"),
    ("fresh", "#8c8e9c"),
    ("idle", "#868c99"),
    ("stale", "#707784"),
    ("unknown", "#888888"),
];
fn rule(symbol: &str, fg: &str) -> String {
    format!("{{equals = \"{symbol}\", fg = \"{fg}\"}}")
}
fn brand() -> String {
    let rules = FAMILIES
        .into_iter()
        .flat_map(|(name, fg)| {
            [
                rule(&glyph(name).unwrap_or_default().to_string(), fg),
                rule(&title(name), fg),
            ]
            .into_iter()
            .chain((name == "gemini").then(|| rule("Agy", fg)))
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{{token = \"$side_icon\", rules = [{rules}]}}")
}
fn band_rules(worker: bool) -> String {
    SWATCHES
        .iter()
        .enumerate()
        .map(|(i, (_, fg))| rule(&stripe(i, worker), fg))
        .collect::<Vec<_>>()
        .join(", ")
}
fn band() -> String {
    let arch = band_rules(false);
    let worker = band_rules(true);
    format!(
        "{{token = \"$side_band\", rules = [{arch}]}}, {{token = \"$side_band_worker\", rules = [{worker}]}}"
    )
}
fn layout() -> String {
    let mut icons = vec![brand()];
    icons.extend(
        STATES[3..6]
            .iter()
            .map(|(name, fg)| format!("{{token = \"$side_{name}_icon\", fg = \"{fg}\"}}")),
    );
    let icons = icons.join(", ");
    let titles=STATES.map(|(name,fg)|format!("{{token = \"$side_{name}\", fg = \"{fg}\", rules = [{{starts_with = \"\u{200b}\", bold = true}}]}}")).join(", ");
    let band = band();
    format!(
        r#"[ui.sidebar.agents]
row_gap = 0
rows = [
  [{{token = "$side_group", bold = true}}],
  [{band}, {icons}, {titles}],
  ["$side_gap"],
]

[ui.sidebar.spaces]
rows = [["state_icon", "workspace", {icons}], ["branch", "git_status"]]"#
    )
}

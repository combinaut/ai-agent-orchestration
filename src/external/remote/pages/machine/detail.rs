use crate::{
    domain::remote::machine::{MachineSnapshot, MachineStatus, WatcherHealth},
    external::remote::pages::agents::time_tag,
};
use maud::{Html, html};

fn watcher_text(health: &WatcherHealth, stale: bool) -> String {
    match health {
        WatcherHealth::Unavailable => "No watcher readings yet.".into(),
        WatcherHealth::Fresh if stale => "Last known fresh".into(),
        WatcherHealth::Fresh => "All fresh".into(),
        WatcherHealth::Disabled => "Watchers disabled".into(),
        WatcherHealth::Stale(names) if names.is_empty() => "Some watchers stale".into(),
        WatcherHealth::Stale(names) => format!("Stale: {}", names.join(", ")),
    }
}

fn detail_meta(snap: &MachineSnapshot, updated: Option<u64>) -> Html {
    let class = if snap.is_stale() {
        "meta stale"
    } else {
        "meta"
    };
    let unavailable = matches!(snap.status, MachineStatus::Unavailable { .. });
    html! {
        dl class=(class) id="d-meta" hidden[unavailable] {
            @for row in &snap.usage {
                dt { (row.provider) " (" (row.window_label) ")" }
                dd { (row.value_text) " · " (row.pace_text) }
            }
            @for metric in &snap.host {
                dt { (metric.label) }
                dd {
                    (metric.value_text)
                    @if !metric.detail_text.is_empty() { " · " (metric.detail_text) }
                }
            }
            @if !snap.active_slots.is_empty() {
                dt { "Active runs" }
                dd {
                    (snap.active_slots.join(", "))
                    @if snap.slots_omitted > 0 { " (+" (snap.slots_omitted) " more)" }
                }
            }
            dt { "Watchers" }
            dd { (watcher_text(&snap.watchers,snap.is_stale())) }
            dt { "Data from" }
            dd id="d-time" { @if let Some(ts) = updated { (time_tag(ts)) } }
        }
    }
}

pub(crate) fn detail_html(snap: &MachineSnapshot) -> Html {
    let updated = match snap.status {
        MachineStatus::Live => Some(snap.captured_utc),
        MachineStatus::Stale { last_ok_utc } => Some(last_ok_utc),
        MachineStatus::Unavailable { .. } => None,
    };
    let (title, role) = match snap.status {
        MachineStatus::Unavailable { .. } => ("Machine unavailable", "Check the Mac"),
        MachineStatus::Stale { .. } => ("This Mac", "Showing last known readings"),
        MachineStatus::Live => ("This Mac", "Usage, load and watchers"),
    };
    html! {
        section id="d" aria-label="Machine details" {
            div class="top b14" id="d-top" {
                h2 id="d-name" { (title) }
                p class="role" id="d-role" { (role) }
            }
            div id="d-banner"{(super::banner_html(snap.status))(super::super::failures(&snap.failures))}
            (detail_meta(snap, updated))
            p class="ro" { "Read-only view. Run orch doctor on the Mac to inspect or repair." }
        }
    }
}

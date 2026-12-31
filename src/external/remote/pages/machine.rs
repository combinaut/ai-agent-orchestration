mod sections;
use sections::{host_section, usage_section, watcher_section};
mod detail;

use super::{Signed, agents::time_tag, split_page};
use crate::domain::remote::machine::{
    HostMetric, LimitBar, MachineSnapshot, MachineStatus, UsageRow, WatcherHealth,
};
pub(crate) use detail::detail_html;
use maud::{Html, html};

pub(crate) const MAX_MACHINE_FRAGMENT_BYTES: usize = 6_144;

fn header_html(snap: &MachineSnapshot) -> Html {
    html! {
        header {
            h1 { "Machine" }
            p aria-live="polite" {
                @match snap.status {
                    MachineStatus::Live if !snap.failures.is_empty() => {
                        "Partial data · " (time_tag(snap.captured_utc))
                    }
                    MachineStatus::Live => { "Updated " (time_tag(snap.captured_utc)) }
                    MachineStatus::Stale { last_ok_utc } => {
                        "Last updated " (time_tag(last_ok_utc))
                    }
                    MachineStatus::Unavailable { since_utc } => {
                        "Unavailable since " (time_tag(since_utc))
                    }
                }
            }
        }
        (banner_html(snap.status))
        (super::failures(&snap.failures))
    }
}

fn banner_html(status: MachineStatus) -> Html {
    html! {
        @match status {
            MachineStatus::Live => {}
            MachineStatus::Stale { last_ok_utc } => {
                p class="banner" role="alert" {
                    "Machine data unreachable — last updated " (time_tag(last_ok_utc))
                }
            }
            MachineStatus::Unavailable { since_utc } => {
                p class="banner" role="alert" {
                    "Cannot read machine data (since " (time_tag(since_utc)) ")"
                }
            }
        }
    }
}

fn bar_html(bar: Option<LimitBar>) -> Html {
    html! {
        @if let Some(limit_bar) = bar {
            progress class=(limit_bar.level.class()) value=(limit_bar.pct) max="100" {}
        }
    }
}

fn render_fragment(snap: &MachineSnapshot, max_slots: usize) -> Html {
    let stale = snap.is_stale();
    let unavailable = matches!(snap.status, MachineStatus::Unavailable { .. });
    let shown_slots = &snap.active_slots[..snap.active_slots.len().min(max_slots)];
    let omitted = snap.slots_omitted + snap.active_slots.len().saturating_sub(shown_slots.len());
    html! {
        div id="machine-root" {
            (header_html(snap))
            @if unavailable {
                article class="card stale-card" {
                    h2 { "Machine data unavailable" }
                    p class="s" { "Check the Mac or refresh in a moment." }
                }
            } @else {
                (usage_section(&snap.usage, stale))
                (host_section(&snap.host, shown_slots, omitted, stale))
                (watcher_section(&snap.watchers, stale))
            }
        }
    }
}

/// Renders the Machine HTML fragment capped at 6 KiB for SSE delivery.
pub(crate) fn fragment(snap: &MachineSnapshot) -> String {
    let mut max_slots = snap.active_slots.len();
    loop {
        let rendered = render_fragment(snap, max_slots).into_string();
        if rendered.len() <= MAX_MACHINE_FRAGMENT_BYTES || max_slots == 0 {
            return rendered;
        }
        max_slots = (max_slots / 2).min(max_slots.saturating_sub(1));
    }
}

pub(crate) fn page(
    signed: &Signed<'_>,
    snap: &MachineSnapshot,
    todo_count: usize,
    fragment: String,
) -> Html {
    let body = Html::from_already_escaped(fragment);
    let detail = detail_html(snap);
    split_page("Machine", "/machine", signed, todo_count, &body, &detail)
}

#[cfg(test)]
mod tests;

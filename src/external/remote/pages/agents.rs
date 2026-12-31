mod shell;

use crate::domain::remote::agents::{
    AgentGroup, AgentRow, AgentsSnapshot, AiFamily, Role, SourceStatus,
};
use jiff::{Timestamp, tz::TimeZone};
use maud::{Html, html};
pub(crate) use shell::page;

pub(crate) const MAX_FRAGMENT_BYTES: usize = 36_864;

pub(super) fn ai_icon(family: &AiFamily) -> Html {
    html! {
        svg class={ "aic " (family.css_class()) } viewBox="0 0 16 16" aria-hidden="true" {
            @match family {
                AiFamily::Claude => { path d="M8 1v14M1 8h14M3 3l10 10M13 3L3 13" {} }
                AiFamily::Codex => { path d="M8 1.5l5.6 3.25v6.5L8 14.5l-5.6-3.25v-6.5z" {} }
                AiFamily::Gemini => { path fill="currentColor" d="M8 1q1 6 7 7-6 1-7 7-1-6-7-7 6-1 7-7z" {} }
                AiFamily::Pi => { circle cx="8" cy="8" r="5.5" {} }
                AiFamily::Cursor | AiFamily::Other(_) | AiFamily::Unknown => { circle cx="8" cy="8" r="4" {} }
            }
        }
    }
}

pub(super) fn time_tag(secs: u64) -> Html {
    let ts = i64::try_from(secs)
        .ok()
        .and_then(|s| Timestamp::from_second(s).ok())
        .unwrap_or(Timestamp::UNIX_EPOCH);
    let iso = ts.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    let local = ts
        .to_zoned_datetime(TimeZone::system())
        .strftime("%H:%M")
        .to_string();
    html! { time datetime=(iso) { (local) } }
}

fn row_html(row: &AgentRow, selected: bool) -> Html {
    let sub = if row.role == Role::Worker { " sub" } else { "" };
    let on = if selected { " on" } else { "" };
    let band = format!("b{}", row.band.min(15));
    let class = format!("row {band}{sub}{on}");
    let ai_text = format!("{} · {}", row.family.label(), row.model_text());
    let state = row.state.label();
    let dot = row.state.dot_class();
    html! {
        li {
            button type="button" class=(class)
                data-id=(row.id)
                data-name=(row.name)
                data-role=(row.role_text())
                data-state=(state)
                data-dot=(dot)
                data-ai=(ai_text)
                data-band=(band)
                aria-current=[selected.then_some("true")] {
                span {
                    b { (row.name) }
                    small class="ai" { (ai_icon(&row.family)) span { (ai_text) } }
                }
                span class="tag" {
                    i class=(dot) aria-hidden="true" {}
                    span { (state) }
                }
            }
        }
    }
}

fn group_html(group: &AgentGroup, stale: bool, first_id: Option<&str>) -> Html {
    let class = if stale { "group stale" } else { "group" };
    html! {
        ul class=(class) {
            @if let Some(arch) = &group.architect {
                (row_html(arch, first_id == Some(arch.id.as_str())))
            }
            @for worker in &group.workers {
                (row_html(worker, first_id == Some(worker.id.as_str())))
            }
        }
    }
}

fn header_html(snap: &AgentsSnapshot) -> Html {
    let working = snap.working_count();
    html! {
        header {
            h1 { "Agents" }
            p aria-live="polite" {
                @match snap.status {
                    SourceStatus::Live => {
                        (working) " working · Updated " (time_tag(snap.captured_utc))
                    }
                    SourceStatus::Stale { last_ok_utc } => {
                        "Last updated " (time_tag(last_ok_utc))
                    }
                    SourceStatus::Unavailable { since_utc } => {
                        "Unavailable since " (time_tag(since_utc))
                    }
                }
            }
        }
        (banners_html(snap))
    }
}

fn banners_html(snap: &AgentsSnapshot) -> Html {
    html! {
        @match snap.status {
            SourceStatus::Live => {}
            SourceStatus::Stale { last_ok_utc } => {
                p class="banner" role="alert" {
                    "Herdr unreachable — last updated " (time_tag(last_ok_utc))
                }
            }
            SourceStatus::Unavailable { since_utc } => {
                p class="banner" role="alert" {
                    "Cannot reach Herdr (since " (time_tag(since_utc)) ")"
                }
            }
        }
        @if snap.order_degraded {
            p class="banner" role="status" {
                "Sidebar order unavailable; showing default colours."
            }
        }
    }
}

fn render_fragment(snap: &AgentsSnapshot) -> Html {
    let stale = snap.is_stale();
    let first_id = snap.all_rows().next().map(|r| r.id.as_str());
    let group_class = if stale { "group stale" } else { "group" };
    html! {
        div id="agents-root" {
            (header_html(snap))
            @if let Some(coord) = &snap.coordinator {
                ul class=(group_class) { (row_html(coord, first_id == Some(coord.id.as_str()))) }
            }
            @if !snap.groups.is_empty() {
                h3 { "Architects and their workers" }
                @for group in &snap.groups { (group_html(group, stale, first_id)) }
            }
            @if !snap.others.is_empty() {
                h3 { "Other agents" }
                ul class=(group_class) {
                    @for other in &snap.others { (row_html(other, first_id == Some(other.id.as_str()))) }
                }
            }
            @if snap.total_shown() == 0 && snap.omitted == 0 && !matches!(snap.status, SourceStatus::Unavailable { .. }) {
                article class="card" {
                    h2 { "No agents running" }
                    p class="s" { "Running agents appear here automatically." }
                }
            }
            @if snap.omitted > 0 {
                p class="s" { "+" (snap.omitted) " more agents not shown" }
            }
        }
    }
}

/// Renders the agents HTML fragment capped at 36 KiB for SSE delivery.
pub(crate) fn fragment(snap: &AgentsSnapshot) -> String {
    let mut trimmed = snap.clone();
    loop {
        let html = render_fragment(&trimmed).into_string();
        if html.len() <= MAX_FRAGMENT_BYTES || !shrink(&mut trimmed) {
            return html;
        }
    }
}

pub(super) fn bounded_html(snap: &AgentsSnapshot) -> Html {
    // `fragment` returns markup produced by `maud::html!`.
    Html::from_already_escaped(fragment(snap))
}

fn shrink(snap: &mut AgentsSnapshot) -> bool {
    if snap.others.pop().is_some() {
        snap.omitted += 1;
        return true;
    }
    if let Some(group) = snap.groups.last_mut()
        && group.workers.pop().is_some()
    {
        snap.omitted += 1;
        return true;
    }
    if let Some(group) = snap.groups.pop() {
        snap.omitted += usize::from(group.architect.is_some());
        return true;
    }
    false
}

#[cfg(test)]
mod tests;

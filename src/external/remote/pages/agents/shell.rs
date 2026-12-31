use super::{ai_icon, bounded_html, time_tag};
use crate::{
    domain::remote::agents::{AgentRow, AgentsSnapshot, AiFamily, SourceStatus},
    external::remote::pages::{Signed, nav_html},
};
use maud::{DOCTYPE, Html, html};

fn detail_meta(first: Option<&AgentRow>, updated: Option<u64>, stale: bool) -> Html {
    let meta_class = if stale { "meta stale" } else { "meta" };
    let status = first.map_or("", |row| row.state.label());
    let dot = first.map_or("", |row| row.state.dot_class());
    let family = first.map_or(&AiFamily::Unknown, |row| &row.family);
    let ai_text = first.map_or_else(String::new, |row| {
        format!("{} · {}", row.family.label(), row.model_text())
    });
    html! {
        dl class=(meta_class) id="d-meta" hidden[first.is_none()] {
            dt { "State" }
            dd {
                span class="tag" {
                    i class=(dot) id="d-dot" aria-hidden="true" {}
                    span id="d-state" { (status) }
                }
            }
            dt { "AI" }
            dd id="d-ai" { (ai_icon(family)) span { (ai_text) } }
            dt { "Updated" }
            dd id="d-time" { @if let Some(ts) = updated { (time_tag(ts)) } }
        }
    }
}

fn detail_banner(status: &SourceStatus) -> Html {
    html! {
        p class="banner" id="d-banner" role="alert" {
            @match status {
                SourceStatus::Live => {}
                SourceStatus::Stale { last_ok_utc } => {
                    "Herdr unreachable — last updated " (time_tag(*last_ok_utc))
                }
                SourceStatus::Unavailable { since_utc } => {
                    "Cannot reach Herdr (since " (time_tag(*since_utc)) ")"
                }
            }
        }
    }
}

fn detail_html(snap: &AgentsSnapshot) -> Html {
    let first = snap.all_rows().next();
    let updated = match snap.status {
        SourceStatus::Live => Some(snap.captured_utc),
        SourceStatus::Stale { last_ok_utc } => Some(last_ok_utc),
        SourceStatus::Unavailable { .. } => None,
    };
    let top_band = first.map_or(14, |row| row.band.min(15));
    let empty_heading = if matches!(snap.status, SourceStatus::Unavailable { .. }) {
        "Herdr unavailable"
    } else {
        "No agents running"
    };
    let name = first.map_or(empty_heading, |row| row.name.as_str());
    let role = first.map_or_else(String::new, AgentRow::role_text);
    html! {
        section id="d" aria-label="Agent details" {
            div class={ "top b" (top_band) } id="d-top" {
                h2 id="d-name" { (name) }
                p class="role" id="d-role" { (role) }
            }
            (detail_banner(&snap.status))
            (detail_meta(first, updated, snap.is_stale()))
            p class="ro" { "Read-only view. Live updates pause when you lock or leave this screen." }
        }
    }
}

pub(crate) fn page(signed: &Signed<'_>, snap: &AgentsSnapshot) -> Html {
    let body = bounded_html(snap);
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                meta name="color-scheme" content="light dark";
                meta name="csrf" content=(signed.csrf);
                meta http-equiv="refresh" content={ (signed.left.as_secs() + 1) ";url=/" };
                title { "Agents - orch" }
                link rel="stylesheet" href="/app.css";
                script defer src="/app.js" {}
            }
            body {
                div id="app" {
                    div id="l" {
                        main id="m" {
                            p class="banner" id="stream-note" role="status" {}
                            (body)
                        }
                        (nav_html("/agents"))
                    }
                    div id="r" {
                        (detail_html(snap))
                    }
                }
            }
        }
    }
}

use super::{ai_icon, bounded_html, time_tag};
use crate::{
    domain::remote::agents::{AgentsSnapshot, AiFamily, SourceStatus},
    external::remote::pages::Signed,
};
use maud::{DOCTYPE, Html, html};

fn detail_html(snap: &AgentsSnapshot) -> Html {
    let first = snap.all_rows().next();
    let updated = match snap.status {
        SourceStatus::Live => Some(snap.captured_utc),
        SourceStatus::Stale { last_ok_utc } => Some(last_ok_utc),
        SourceStatus::Unavailable { .. } => None,
    };
    let top_band = first.map_or(14, |row| row.band.min(15));
    let name = first.map_or("No agents running", |row| row.name.as_str());
    let role = first.map_or_else(String::new, |row| row.role_text());
    let state = first.map_or("", |row| row.state.label());
    let dot = first.map_or("", |row| row.state.dot_class());
    let family = first.map_or(&AiFamily::Unknown, |row| &row.family);
    let ai_text = first.map_or_else(String::new, |row| {
        format!("{} · {}", row.family.label(), row.model_text())
    });
    let meta_class = if snap.is_stale() {
        "meta stale"
    } else {
        "meta"
    };
    html! {
        section id="d" aria-label="Agent details" {
            div class={ "top b" (top_band) } id="d-top" {
                h2 id="d-name" { (name) }
                p class="role" id="d-role" { (role) }
            }
            p class="banner" id="d-banner" role="alert" {
                @if let SourceStatus::Stale { last_ok_utc } = snap.status {
                    "Herdr unreachable — last updated " (time_tag(last_ok_utc))
                }
            }
            dl class=(meta_class) id="d-meta" hidden[first.is_none()] {
                dt { "State" }
                dd {
                    span class="tag" {
                        i class=(dot) id="d-dot" aria-hidden="true" {}
                        span id="d-state" { (state) }
                    }
                }
                dt { "AI" }
                dd id="d-ai" {
                    (ai_icon(family))
                    span { (ai_text) }
                }
                dt { "Updated" }
                dd id="d-time" {
                    @if let Some(ts) = updated { (time_tag(ts)) }
                }
            }
            p class="ro" { "Read-only view. Live updates pause when you lock or leave this screen." }
        }
    }
}

fn nav_html() -> Html {
    html! {
        nav aria-label="Screens" {
            a href="/agents" aria-current="page" {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    circle cx="8" cy="8" r="4" {}
                    circle cx="17" cy="10" r="3" {}
                    path d="M1 21c0-9 14-9 14 0M17 16c4 0 6 2 6 5" {}
                }
                "Agents"
            }
            a href="/devices" {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    path d="M5 11h14v10H5zM8 11V7a4 4 0 0 1 8 0v4" {}
                }
                "Devices"
            }
            a href="/log" {
                svg class="ic" viewBox="0 0 24 24" aria-hidden="true" {
                    path d="M4 6h16M4 12h16M4 18h10" {}
                }
                "Log"
            }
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
                            (body)
                            p class="banner" id="stream-note" role="status" {}
                        }
                        (nav_html())
                    }
                    div id="r" {
                        (detail_html(snap))
                    }
                }
            }
        }
    }
}

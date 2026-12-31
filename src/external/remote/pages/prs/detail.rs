use crate::{
    domain::remote::prs::{PrItem, PrsSnapshot, PrsStatus},
    external::remote::pages::agents::time_tag,
};
use maud::{Html, html};

fn item_rows(item: &PrItem) -> Html {
    html! {
        dt { "Pull request" }
        dd { (item.repo) "#" (item.number) }
        dt { "Status" }
        dd {
            span class="tag" {
                i class=(item.state.dot_class()) aria-hidden="true" {}
                span { (item.state.label()) }
            }
        }
        @if !item.owner.is_empty() { dt { "Owner" } dd { (item.owner) } }
        @if !item.base.is_empty() { dt { "Base" } dd { (item.base) } }
        @if !item.head_short.is_empty() { dt { "Head" } dd { (item.head_short) } }
        dt { "Gate" }
        dd { (item.gate.label()) }
        @if !item.failures.is_empty() {
            dt { "Failing" }
            dd { (item.failures.join(", ")) }
        }
        dt { "GitHub" }
        dd {
            a href=(item.url) target="_blank" rel="noopener noreferrer" { "Open on GitHub" }
        }
    }
}

fn detail_meta(first: Option<&PrItem>, updated: Option<u64>, stale: bool) -> Html {
    let class = if stale { "meta stale" } else { "meta" };
    html! {
        dl class=(class) id="d-meta" hidden[first.is_none()] {
            @if let Some(item) = first { (item_rows(item)) }
            dt { "Updated" }
            dd id="d-time" { @if let Some(ts) = updated { (time_tag(ts)) } }
        }
    }
}

fn detail_banner(status: PrsStatus) -> Html {
    html! {
        p class="banner" id="d-banner" role="alert" {
            @match status {
                PrsStatus::Stale { last_ok_utc } => {
                    "PR data from " (time_tag(last_ok_utc)) " — showing last known list."
                }
                PrsStatus::Unavailable { since_utc } => {
                    "Cannot read watcher PR data (since " (time_tag(since_utc)) ")"
                }
                PrsStatus::Live | PrsStatus::Unconfigured => {}
            }
        }
    }
}

fn detail_heading(snap: &PrsSnapshot) -> (&'static str, &str, String) {
    match (snap.items.first(), snap.status) {
        (Some(item), _) => {
            let sub = if item.owner.is_empty() {
                format!("{}#{}", item.repo, item.number)
            } else {
                format!("{}#{} · {}", item.repo, item.number, item.owner)
            };
            (item.state.band(), item.title.as_str(), sub)
        }
        (None, PrsStatus::Unconfigured) => (
            "b14",
            "Pull requests not set up",
            "Set pr.author in orch settings".into(),
        ),
        (None, PrsStatus::Unavailable { .. }) => {
            ("b14", "Pull requests unavailable", "Check the Mac".into())
        }
        (None, _) => ("b14", "No open pull requests", "All clear".into()),
    }
}

pub(crate) fn detail_html(snap: &PrsSnapshot) -> Html {
    let first = snap.items.first();
    let updated = match snap.status {
        PrsStatus::Live => Some(snap.captured_utc),
        PrsStatus::Stale { last_ok_utc } => Some(last_ok_utc),
        PrsStatus::Unavailable { .. } | PrsStatus::Unconfigured => None,
    };
    let (band, title, role) = detail_heading(snap);
    html! {
        section id="d" aria-label="Pull request details" {
            div class={ "top " (band) } id="d-top" {
                h2 id="d-name" { (title) }
                p class="role" id="d-role" { (role) }
            }
            (detail_banner(snap.status))
            (detail_meta(first, updated, snap.is_stale()))
            p class="ro" { "CI and the sweep are checked again at the merge." }
        }
    }
}

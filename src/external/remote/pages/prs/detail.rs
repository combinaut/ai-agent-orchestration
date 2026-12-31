use crate::{
    domain::remote::prs::{PrItem, PrsSnapshot, PrsStatus},
    external::remote::pages::agents::time_tag,
};
use maud::{Html, html};

fn item_rows(stale: bool, item: &PrItem) -> Html {
    html! {
        dt { "Pull request" }
        dd { (item.repo) "#" (item.number) }
        dt { "Status" }
        dd {
            span class="tag" {
                i class=(if stale{""}else{item.state.dot_class()}) aria-hidden="true" {}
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
            @if let Some(item) = first { (item_rows(stale,item)) }
            dt { "Updated" }
            dd id="d-time" { @if let Some(ts) = updated { (time_tag(ts)) } }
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
            (
                if snap.is_stale() {
                    "b14"
                } else {
                    item.state.band()
                },
                item.title.as_str(),
                sub,
            )
        }
        (None, PrsStatus::Unconfigured) => (
            "b14",
            "Pull requests not set up",
            "Set pr.author in orch settings".into(),
        ),
        (None, PrsStatus::Unavailable { .. }) => {
            ("b14", "Pull requests unavailable", "Check the Mac".into())
        }
        (None, _) => (
            "b14",
            super::empty_title(snap).unwrap_or("Select a pull request"),
            String::new(),
        ),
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
            div id="d-banner"{(super::banner_html(snap.status))(super::super::failures(&snap.failures))}
            (detail_meta(first, updated, snap.is_stale()))
            p class="ro" { "CI and the sweep are checked again at the merge." }
        }
    }
}

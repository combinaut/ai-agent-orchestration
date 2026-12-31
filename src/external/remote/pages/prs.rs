mod detail;

use super::{Signed, agents::time_tag, split_page};
use crate::domain::remote::prs::{PrItem, PrsSnapshot, PrsStatus};
pub(crate) use detail::detail_html;
use maud::{Html, html};

pub(crate) const MAX_PRS_FRAGMENT_BYTES: usize = 288 * 1024;

fn header_html(snap: &PrsSnapshot) -> Html {
    let count = snap.total_count();
    html! {
        header {
            h1 { "PRs" }
            p aria-live="polite" {
                @match snap.status {
                    PrsStatus::Live if snap.unreadable > 0 => {
                        (count) " readable · Partial data · " (time_tag(snap.captured_utc))
                    }
                    PrsStatus::Live if !snap.failures.is_empty() => {
                        (count) " open · Partial data · " (time_tag(snap.captured_utc))
                    }
                    PrsStatus::Live => { (count) " open · Updated " (time_tag(snap.captured_utc)) }
                    PrsStatus::Stale { last_ok_utc } => {
                        (count) " open · PR data from " (time_tag(last_ok_utc))
                    }
                    PrsStatus::Unavailable { since_utc } => {
                        "Unavailable since " (time_tag(since_utc))
                    }
                    PrsStatus::Unconfigured => { "Setup · " (time_tag(snap.captured_utc)) }
                }
            }
        }
        (banner_html(snap.status))
        (warnings(snap))
    }
}

fn banner_html(status: PrsStatus) -> Html {
    html! {
        @match status {
            PrsStatus::Stale { last_ok_utc } => {
                p class="banner" role="alert" {
                    "PR data from " (time_tag(last_ok_utc)) " — showing last known list."
                }
            }
            PrsStatus::Unavailable { since_utc } => {
                p class="banner" role="alert" {
                    "Cannot read watcher PR data (since " (time_tag(since_utc)) ")"
                }
            }
            PrsStatus::Live | PrsStatus::Unconfigured => {}
        }
    }
}

fn warnings(snap: &PrsSnapshot) -> Html {
    html! {
        @if snap.unreadable > 0 {
            p class="banner" role="alert" { (snap.unreadable) " unreadable · excluded from the list" }
        }
        (super::failures(&snap.failures))
    }
}

fn card_body(stale: bool, item: &PrItem) -> Html {
    html! {
        p class="s" {
            span class="pr" { (item.repo) "#" (item.number) }
            @if !item.owner.is_empty() { " · " span class="owner" { (item.owner) } }
        }
        h2 { (item.title) }
        p class="tag" {
            i class=(if stale { "" } else { item.state.dot_class() }) aria-hidden="true" {}
            span { (item.state.label()) }
        }
        p class="s" { "Gate: " span class="gate" { (item.gate.label()) } }
        a class="ext" href=(item.url) target="_blank" rel="noopener noreferrer" { "Open on GitHub" }
    }
}

fn card_html(item: &PrItem, selected: bool, stale: bool) -> Html {
    let class = match (selected, stale) {
        (true, true) => "card sel on stale-card",
        (true, false) => "card sel on",
        (false, true) => "card sel stale-card",
        (false, false) => "card sel",
    };
    html! {
        article class=(class) data-id=(item.id) data-band=(if stale { "b14" } else { item.state.band() })
            data-base=(item.base) data-head=(item.head_short)
            data-failures=(item.failures.join(", ")) aria-current=[selected.then_some("true")] {
            (card_body(stale,item))
        }
    }
}

fn empty_title(snap: &PrsSnapshot) -> &'static str {
    if snap.total_count() == 0
        && snap.status == PrsStatus::Live
        && snap.failures.is_empty()
        && snap.unreadable == 0
    {
        "No open pull requests"
    } else {
        "Pull requests unavailable"
    }
}

fn body_html(snap: &PrsSnapshot) -> Html {
    let shown = &snap.items;
    let omitted = snap.omitted;
    let first = shown.first().map(|item| item.id.as_str());
    let stale = snap.is_stale();
    match snap.status {
        PrsStatus::Unconfigured => html! {
            article class="card" {
                h2 class="empty-title" { "Pull requests not set up" }
                p class="s" { "Set pr.author in orch settings to list open PRs." }
            }
        },
        PrsStatus::Unavailable { .. } => html! {
            article class="card stale-card" {
                h2 class="empty-title" { "Pull requests unavailable" }
                p class="s" { "Check the Mac or refresh in a moment." }
            }
        },
        PrsStatus::Live | PrsStatus::Stale { .. } => html! {
            @if shown.is_empty() {
                article class="card" { h2 class="empty-title" { (empty_title(snap)) } }
            }
            @for item in shown {
                (card_html(item, first == Some(item.id.as_str()), stale))
            }
            @if omitted > 0 {
                p class="s" { "+" (omitted) " more PRs not shown" }
            }
            p class="hint" { "CI and the sweep are checked again at the merge." }
        },
    }
}

pub(crate) fn fragment(snap: &PrsSnapshot) -> String {
    let html = html! {
        div id="prs-root" data-count=(snap.total_count()) {
            (header_html(snap))
            (body_html(snap))
        }
    }
    .into_string();
    if html.len() > MAX_PRS_FRAGMENT_BYTES {
        return html! {
            div id="prs-root" data-count=(snap.total_count()) {
                p class="banner" role="alert" { "Pull request list too large" }
            }
        }
        .into_string();
    }
    html
}

pub(crate) fn page(
    signed: &Signed<'_>,
    snap: &PrsSnapshot,
    todo_count: usize,
    fragment: String,
) -> Html {
    let body = Html::from_already_escaped(fragment);
    let detail = detail_html(snap);
    split_page("PRs", "/prs", signed, todo_count, &body, &detail)
}

#[cfg(test)]
mod tests;

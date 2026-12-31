mod detail;

use super::{Signed, agents::time_tag, split_page};
use crate::domain::remote::prs::{PrItem, PrsSnapshot, PrsStatus};
pub(crate) use detail::detail_html;
use maud::{Html, html};

pub(crate) const MAX_PRS_FRAGMENT_BYTES: usize = 10_240;

fn header_html(snap: &PrsSnapshot) -> Html {
    let count = snap.total_count();
    html! {
        header {
            h1 { "PRs" }
            p aria-live="polite" {
                @match snap.status {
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
        (super::failures(&snap.failures))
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

fn card_body(stale: bool, item: &PrItem, sub: &str, failures: &str) -> Html {
    html! {
        p class="s ellip" { (sub) }
        h2 { (item.title) }
        p class="tag" {
            i class=(if stale { "" } else { item.state.dot_class() }) aria-hidden="true" {}
            span { (item.state.label()) }
        }
        p class="s" { "Gate: " (item.gate.label()) }
        @if !failures.is_empty() { p class="s" { "Failing: " (failures) } }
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
    let target = format!("{}#{}", item.repo, item.number);
    let sub = if item.owner.is_empty() {
        target.clone()
    } else {
        format!("{target} · {}", item.owner)
    };
    let failures = item.failures.join(", ");
    html! {
        article class=(class) data-id=(item.id) data-band=(if stale { "b14" } else { item.state.band() })
            data-title=(item.title) data-pr=(target) data-owner=(item.owner)
            data-base=(item.base) data-head=(item.head_short) data-gate=(item.gate.label())
            data-failures=(failures) aria-current=[selected.then_some("true")] {
            (card_body(stale,item, &sub, &failures))
        }
    }
}

fn empty_title(snap: &PrsSnapshot) -> Option<&'static str> {
    super::empty_title(
        snap.total_count(),
        snap.status == PrsStatus::Live && snap.failures.is_empty(),
        "No open pull requests",
        "Pull requests unavailable",
    )
}
fn body_html(snap: &PrsSnapshot, shown: &[PrItem], omitted: usize) -> Html {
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
            @if let Some(title) = empty_title(snap) {
                article class="card" { h2 class="empty-title" { (title) } }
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

fn render_limited(snap: &PrsSnapshot, limit: usize) -> Html {
    let shown = &snap.items[..limit];
    let omitted = snap.omitted + snap.items.len().saturating_sub(limit);
    html! {
        div id="prs-root" data-count=(snap.total_count()) {
            (header_html(snap))
            (body_html(snap, shown, omitted))
        }
    }
}

/// Renders the PRs HTML fragment capped at 10 KiB for SSE delivery.
pub(crate) fn fragment(snap: &PrsSnapshot) -> String {
    let mut limit = snap.items.len();
    loop {
        let rendered = render_limited(snap, limit).into_string();
        if rendered.len() <= MAX_PRS_FRAGMENT_BYTES || limit == 0 {
            return rendered;
        }
        limit = (limit / 2).min(limit.saturating_sub(1));
    }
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

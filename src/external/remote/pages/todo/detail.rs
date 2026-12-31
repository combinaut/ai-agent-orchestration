use crate::{
    domain::remote::todo::{TodoItem, TodoKind, TodoSnapshot, TodoStatus},
    external::remote::pages::agents::time_tag,
};
use maud::{Html, html};

fn detail_extra(item: &TodoItem) -> Html {
    html! {
        @match &item.kind {
            TodoKind::Merge { pr_url, pr_label } => {
                dt { "GitHub" }
                dd {
                    a href=(pr_url) target="_blank" rel="noopener noreferrer" { (pr_label) }
                }
            }
            TodoKind::Question { choices, in_pane, queued } => {
                @if !choices.is_empty() {
                    dt { "Choices" }
                    dd {
                        ol class="choices" {
                            @for choice in choices { li { (choice) } }
                        }
                    }
                }
                @if *in_pane { dt { "Where" } dd { "Answer in pane on Mac" } }
                @if *queued { dt { "Status" } dd { "Answer queued on Mac" } }
            }
            TodoKind::Stuck { reason, minutes } => {
                dt { "State" }
                dd {
                    span class="tag" {
                        i class=(reason.dot_class()) aria-hidden="true" {}
                        span { (reason.label(*minutes)) }
                    }
                }
            }
        }
    }
}

fn detail_meta(first: Option<&TodoItem>, updated: Option<u64>) -> Html {
    html! {
        dl class="meta" id="d-meta" hidden[first.is_none()] {
            @if let Some(item) = first {
                dt { "Owner" }
                dd id="d-owner" { (item.owner) }
                @if let Some(age) = &item.age {
                    dt { "Waiting" }
                    dd id="d-age" { (age) }
                }
                (detail_extra(item))
            }
            dt { "Updated" }
            dd id="d-time" { @if let Some(ts) = updated { (time_tag(ts)) } }
        }
    }
}

pub(crate) fn detail_html(snap: &TodoSnapshot) -> Html {
    let first = snap.all_items().next();
    let updated = match snap.status {
        TodoStatus::Live => Some(snap.captured_utc),
        TodoStatus::Stale { last_ok_utc } => Some(last_ok_utc),
        TodoStatus::Unavailable { .. } => None,
    };
    let (band, title, role) = match first {
        Some(item) => (
            item.kind.band(),
            item.title.as_str(),
            format!("{} · {}", item.kind.label(), item.owner),
        ),
        None => (
            "b14",
            super::empty_title(snap).unwrap_or("Select an item"),
            String::new(),
        ),
    };
    html! {
        section id="d" aria-label="To-do details" {
            div class={ "top " (band) } id="d-top" {
                h2 id="d-name" { (title) }
                p class="role" id="d-role" { (role) }
            }
            div id="d-banner" { (super::banners_html(snap)) }
            (detail_meta(first, updated))
            p class="ro" { "Read-only view. Answer questions or approve merges on the Mac." }
        }
    }
}

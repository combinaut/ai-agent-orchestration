mod detail;

use super::{Signed, agents::time_tag, split_page};
use crate::domain::remote::todo::{TodoItem, TodoKind, TodoSnapshot, TodoStatus};
pub(crate) use detail::detail_html;
use maud::{Html, html};

pub(crate) const MAX_TODO_FRAGMENT_BYTES: usize = 12_288;

fn header_html(snap: &TodoSnapshot) -> Html {
    let count = snap.total_count();
    let noun = if count == 1 {
        "1 item needs you"
    } else {
        "items need you"
    };
    html! {
        header {
            h1 { "To do" }
            p aria-live="polite" {
                @match snap.status {
                    TodoStatus::Live if snap.is_stale() => { "Partial data · " (time_tag(snap.captured_utc)) }
                    TodoStatus::Live if count == 0 => { "Updated " (time_tag(snap.captured_utc)) }
                    TodoStatus::Live if count == 1 => { (noun) " · Updated " (time_tag(snap.captured_utc)) }
                    TodoStatus::Live => { (count) " " (noun) " · Updated " (time_tag(snap.captured_utc)) }
                    TodoStatus::Stale { last_ok_utc } => { "Last updated " (time_tag(last_ok_utc)) }
                    TodoStatus::Unavailable { since_utc } => { "Unavailable since " (time_tag(since_utc)) }
                }
            }
        }
        (banners_html(snap))
    }
}

fn banners_html(snap: &TodoSnapshot) -> Html {
    html! {
        @match snap.status {
            TodoStatus::Live => {}
            TodoStatus::Stale { last_ok_utc } => {
                p class="banner" role="alert" {
                    "To-do data unreachable — last updated " (time_tag(last_ok_utc))
                }
            }
            TodoStatus::Unavailable { since_utc } => {
                p class="banner" role="alert" {
                    "Cannot read to-do data (since " (time_tag(since_utc)) ")"
                }
            }
        }
        @for (name,since) in &snap.failures {
            p class="banner" role="alert" { (name) " unavailable since " (time_tag(*since)) }
        }
        @if let Some(ts) = snap.watcher_stale_utc {
            p class="banner" role="status" {
                "To-do watcher stale — last run " (time_tag(ts))
            }
        }
    }
}

fn card_body(item: &TodoItem) -> Html {
    html! {
        @match &item.kind {
            TodoKind::Merge { pr_url, pr_label } => {
                p class="s" { (pr_label) }
                a class="ext" href=(pr_url) target="_blank" rel="noopener noreferrer" {
                    "Open PR on GitHub"
                }
            }
            TodoKind::Question { choices, in_pane, queued } => {
                @if !choices.is_empty() {
                    ol class="choices" {
                        @for choice in choices { li { (choice) } }
                    }
                }
                @if *in_pane { p class="s" data-field="Where" { "Answer in pane on Mac" } }
                @if *queued { p class="s" data-field="Status" { "Answer queued on Mac" } }
            }
            TodoKind::Stuck { reason, minutes } => {
                p class="tag" {
                    i class=(reason.dot_class()) aria-hidden="true" {}
                    span { (reason.label(*minutes)) }
                }
            }
        }
    }
}

fn card_html(item: &TodoItem, selected: bool, stale: bool) -> Html {
    let mut class = String::from("card sel");
    if selected {
        class.push_str(" on");
    }
    if stale {
        class.push_str(" stale-card");
    }
    let age = item.age.as_deref().unwrap_or("");
    let meta = if age.is_empty() {
        item.owner.clone()
    } else {
        format!("{} · {age}", item.owner)
    };
    html! {
        article class=(class)
            data-id=(item.id)
            data-kind=(item.kind.label())
            data-band=(item.kind.band())
            data-owner=(item.owner)
            data-title=(item.title)
            data-age=(age)
            aria-current=[selected.then_some("true")] {
            p class="s" {
                (meta)
                @if item.reminder_due { " · Reminder due" }
            }
            h2 { (item.title) }
            (card_body(item))
        }
    }
}

fn section_html(heading: &str, items: &[TodoItem], first: Option<&str>, stale: bool) -> Html {
    html! {
        @if !items.is_empty() {
            h3 { (heading) }
            @for item in items {
                (card_html(item, first == Some(item.id.as_str()), stale))
            }
        }
    }
}

fn empty_title(snap: &TodoSnapshot) -> Option<&'static str> {
    if snap.total_count() != 0 {
        return None;
    }
    Some(if snap.is_stale() {
        "To-do list unavailable"
    } else {
        "Nothing needs you right now"
    })
}

fn render_fragment(snap: &TodoSnapshot) -> Html {
    let stale = snap.is_stale();
    let first = snap.all_items().next().map(|item| item.id.as_str());
    html! {
        div id="todo-root" data-count=(snap.total_count()) {
            (header_html(snap))
            (section_html("Merges to approve", &snap.merges, first, stale))
            (section_html("Questions", &snap.questions, first, stale))
            (section_html("Stuck agents", &snap.stuck, first, stale))
            @if let Some(title)=empty_title(snap) {
                article class="card" {
                    h2 class="empty-title" { (title) }
                    p class="s" { @if stale { "Check the Mac or refresh in a moment." } @else { "Your agents keep working. Read-only view." } }
                }
            }
            @if snap.omitted > 0 {
                p class="s" { "+" (snap.omitted) " more items not shown" }
            }
            @if snap.snoozed > 0 {
                p class="s" { (snap.snoozed) " snoozed on Mac" }
            }
        }
    }
}

/// Renders the To-do HTML fragment capped at 12 KiB for SSE delivery.
pub(crate) fn fragment(snap: &TodoSnapshot) -> String {
    let mut trimmed = snap.clone();
    loop {
        let rendered = render_fragment(&trimmed).into_string();
        if rendered.len() <= MAX_TODO_FRAGMENT_BYTES || !shrink(&mut trimmed) {
            return rendered;
        }
    }
}

pub(crate) fn page(signed: &Signed<'_>, published: &crate::watchers::remote::Published) -> Html {
    let snap = &published.todo;
    let body = Html::from_already_escaped(published.todo_fragment.clone());
    let detail = detail_html(snap);
    split_page("To do", "/todo", signed, snap.total_count(), &body, &detail)
}

fn shrink(snap: &mut TodoSnapshot) -> bool {
    for list in [&mut snap.stuck, &mut snap.questions, &mut snap.merges] {
        if list.pop().is_some() {
            snap.omitted += 1;
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;

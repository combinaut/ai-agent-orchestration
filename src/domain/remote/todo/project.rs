use super::{
    MAX_AGE, MAX_CHOICE, MAX_CHOICES, MAX_OWNER, MAX_TEXT, MAX_TITLE, MAX_TODO_ITEMS, StuckInput,
    TodoInputs, TodoItem, TodoKind, TodoSnapshot, TodoStatus, clean_text, safe_name, stable_id,
};
use crate::domain::todo::{
    choices,
    follow::{PANE, Row},
    item::{age_tag, raw_owner, strip_target},
    target,
};

pub(super) fn build(inputs: &TodoInputs<'_>) -> TodoSnapshot {
    let total = inputs.open_rows.len() + inputs.stuck.len();
    let (mut merges, mut questions) = (Vec::new(), Vec::new());
    for row in inputs.open_rows {
        let item = project_wait(row, inputs);
        let list = if matches!(item.kind, TodoKind::Merge { .. }) {
            &mut merges
        } else {
            &mut questions
        };
        if list.len() < MAX_TODO_ITEMS {
            list.push(item);
        }
    }
    questions.truncate(MAX_TODO_ITEMS - merges.len());
    let stuck = inputs
        .stuck
        .iter()
        .take(MAX_TODO_ITEMS - merges.len() - questions.len())
        .map(project_stuck)
        .collect();

    let mut snapshot = TodoSnapshot {
        rev: 0,
        captured_utc: inputs.now_utc,
        status: TodoStatus::Live,
        failures: vec![],
        merges,
        questions,
        stuck,
        later: None,
        snoozed: inputs.snoozed,
        omitted: total.saturating_sub(MAX_TODO_ITEMS),
    };
    snapshot.share_texts();
    snapshot
}

pub(super) fn project_wait(row: &Row, inputs: &TodoInputs<'_>) -> TodoItem {
    let clean_owner = safe_name(
        inputs
            .format
            .map_or_else(|| row.wait().owner, |format| raw_owner(row, format)),
        "Unknown owner",
        MAX_OWNER,
    );
    let clean_owner = clean_owner
        .strip_prefix("Architect::")
        .unwrap_or(&clean_owner)
        .replace("::", " ");
    let age = age_tag(&row.display).map(|tag| clean_text(tag, MAX_AGE));
    let body = strip_target(&row.text);
    let raw_title = body.strip_prefix(PANE).unwrap_or(body);
    let key = super::wait_key(row);
    let kind = wait_kind(row, inputs.queued_item_ids.contains(&key));
    let title_src = title_for(row, &kind, raw_title);
    let (title, text) = title_and_text(&title_src, "Question");
    let answer = (!inputs.queued_item_ids.contains(&key))
        .then(|| super::answer::fields(row))
        .flatten();
    TodoItem {
        answer,
        id: stable_id("w", &key),
        owner: clean_owner,
        title,
        text,
        text_on_mac: false,
        age,
        reminder_due: inputs.due_ids.contains(&row.id),
        kind,
    }
}

fn title_for(row: &Row, kind: &TodoKind, raw_title: &str) -> String {
    if let Some(q) = crate::domain::todo::question::parse(&row.text) {
        return q.title.to_owned();
    }
    match kind {
        TodoKind::Question { choices, .. } if !choices.is_empty() => strip_choices(raw_title),
        _ => raw_title.to_owned(),
    }
}

fn strip_choices(text: &str) -> String {
    let Ok(pattern) = crate::domain::todo::CHOICE.as_ref() else {
        return text.into();
    };
    pattern
        .split(text)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn wait_kind(row: &Row, queued: bool) -> TodoKind {
    if !queued
        && let Some(link) = target::parse(&row.text)
        && let Some((repo, num)) = link
            .endpoint
            .strip_prefix("repos/")
            .and_then(|s| s.rsplit_once("/pulls/"))
        && link.url.len() <= 2048
    {
        let pr_label = clean_text(&format!("{repo}#{num}"), MAX_TITLE);
        return TodoKind::Merge {
            pr_url: link.url,
            pr_label,
        };
    }
    let options = choices(&row.text)
        .into_iter()
        .take(MAX_CHOICES)
        .map(|choice| safe_name(choice, "Hidden", MAX_CHOICE))
        .collect();
    TodoKind::Question {
        choices: options,
        in_pane: row.in_pane(),
        queued,
    }
}

/// The text is there only when the title is cut.
fn title_and_text(raw: &str, fallback: &str) -> (String, Option<String>) {
    let title = safe_name(raw, fallback, MAX_TITLE);
    let text = safe_name(raw, fallback, MAX_TEXT);
    let cut = text != title;
    (title, cut.then_some(text))
}

fn project_stuck(input: &StuckInput) -> TodoItem {
    let (title, text) = title_and_text(&input.name, "Agent");
    TodoItem {
        answer: None,
        id: stable_id("s", &input.key),
        owner: safe_name(&input.owner, "Owner unavailable", MAX_OWNER),
        title,
        text,
        text_on_mac: false,
        age: input.minutes.map(super::types::age),
        reminder_due: false,
        kind: TodoKind::Stuck {
            reason: input.reason,
            minutes: input.minutes,
        },
    }
}

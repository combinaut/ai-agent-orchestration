use super::{
    MAX_AGE, MAX_CHOICE, MAX_CHOICES, MAX_OWNER, MAX_TITLE, MAX_TODO_ITEMS, StuckInput, TodoInputs,
    TodoItem, TodoKind, TodoSnapshot, TodoStatus, clean_text, safe_name, stable_id,
};
use crate::domain::todo::{
    choices,
    follow::{PANE, Row},
    item::{age_tag, owner, strip_target},
    target,
};

pub(super) fn build(inputs: &TodoInputs<'_>) -> TodoSnapshot {
    let mut merges = Vec::new();
    let mut questions = Vec::new();
    for row in inputs.open_rows {
        let item = project_wait(row, inputs);
        if matches!(item.kind, TodoKind::Merge { .. }) {
            merges.push(item);
        } else {
            questions.push(item);
        }
    }
    let mut stuck: Vec<TodoItem> = inputs.stuck.iter().map(project_stuck).collect();
    let omitted = cap_lists(&mut merges, &mut questions, &mut stuck);
    TodoSnapshot {
        rev: 0,
        captured_utc: inputs.now_utc,
        status: TodoStatus::Live,
        watcher_stale_utc: inputs.watcher_stale_utc,
        merges,
        questions,
        stuck,
        snoozed: inputs.snoozed,
        omitted,
    }
}

fn project_wait(row: &Row, inputs: &TodoInputs<'_>) -> TodoItem {
    let raw_owner = owner(row, inputs.format);
    let clean_owner = safe_name(&raw_owner, "Unknown owner", MAX_OWNER);
    let age = age_tag(&row.display).map(|tag| clean_text(tag, MAX_AGE));
    let body = strip_target(&row.text);
    let raw_title = body.strip_prefix(PANE).unwrap_or(body);
    let kind = wait_kind(row, inputs);
    let title_src = match &kind {
        TodoKind::Question { choices, .. } if !choices.is_empty() => strip_choices(raw_title),
        _ => raw_title,
    };
    TodoItem {
        id: stable_id("w", &row.id),
        owner: clean_owner,
        title: clean_text(title_src, MAX_TITLE),
        age,
        reminder_due: inputs.due_ids.contains(&row.id),
        kind,
    }
}

fn strip_choices(text: &str) -> &str {
    text.split_once("[1:")
        .map(|(head, _)| head.trim_end())
        .filter(|head| !head.is_empty())
        .unwrap_or(text)
}

fn wait_kind(row: &Row, inputs: &TodoInputs<'_>) -> TodoKind {
    if let Some(link) = target::parse(&row.text)
        && let Some((repo, num)) = pull_label(&link.url)
    {
        let pr_label = format!("{repo}#{num}");
        return TodoKind::Merge {
            pr_url: link.url,
            pr_label,
        };
    }
    let options = choices(&row.text)
        .into_iter()
        .take(MAX_CHOICES)
        .map(|choice| clean_text(choice, MAX_CHOICE))
        .collect();
    TodoKind::Question {
        choices: options,
        in_pane: row.in_pane(),
        queued: inputs.queued_item_ids.contains(&row.id),
    }
}

fn pull_label(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let (repo, num) = rest.rsplit_once("/pull/")?;
    (!repo.is_empty() && !num.is_empty()).then_some((repo, num))
}

fn project_stuck(input: &StuckInput) -> TodoItem {
    TodoItem {
        id: stable_id("s", &input.key),
        owner: safe_name(&input.owner, "Unknown owner", MAX_OWNER),
        title: safe_name(&input.name, "Agent", MAX_TITLE),
        age: input.minutes.map(|m| format!("{m}m")),
        reminder_due: false,
        kind: TodoKind::Stuck {
            reason: input.reason,
            minutes: input.minutes,
        },
    }
}

fn cap_lists(
    merges: &mut Vec<TodoItem>,
    questions: &mut Vec<TodoItem>,
    stuck: &mut Vec<TodoItem>,
) -> usize {
    let total = merges.len() + questions.len() + stuck.len();
    let mut left = MAX_TODO_ITEMS;
    for list in [merges, questions, stuck] {
        let keep = list.len().min(left);
        list.truncate(keep);
        left -= keep;
    }
    total.saturating_sub(MAX_TODO_ITEMS)
}

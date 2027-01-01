use super::{HOSTILE, check_rows, decode};
use crate::domain::remote::todo::{self, TodoItem, TodoKind};
use serde_json::json;

#[test]
fn sixty_four_todos_with_the_longest_texts_fit() {
    let crabs = |count| "🦀".repeat(count);
    let mut snapshot = todo::empty(1);
    let row = TodoItem {
        id: format!("w-{}", "0".repeat(16)),
        title: crabs(todo::MAX_TITLE),
        text: Some(crabs(todo::MAX_TEXT)),
        owner: crabs(todo::MAX_OWNER),
        age: Some(crabs(todo::MAX_AGE)),
        reminder_due: false,
        kind: TodoKind::Question {
            choices: vec![crabs(todo::MAX_CHOICE); todo::MAX_CHOICES],
            in_pane: false,
            queued: false,
        },
    };
    snapshot.questions = vec![row; todo::MAX_TODO_ITEMS];
    let view = decode(&snapshot, 832);
    assert_eq!(view["questions"].as_array().unwrap().len(), 64);
    assert_eq!(view["omitted"], 0);
}

#[test]
fn todo_counts_dropped_rows_across_sections() {
    let mut snapshot = todo::empty(1);
    let row = TodoItem {
        id: "q".into(),
        title: HOSTILE.repeat(2000),
        text: None,
        owner: "owner".into(),
        age: None,
        reminder_due: false,
        kind: TodoKind::Question {
            choices: vec![],
            in_pane: false,
            queued: true,
        },
    };
    snapshot.questions = vec![row.clone(); 63];
    snapshot.stuck.push(row.clone());
    let view = decode(&snapshot, 832);
    check_rows(&view, "questions", 64, &row.title);
    assert_eq!(view["stuck"], json!([]));
    assert_eq!(view["questions"][0]["kind"]["data"]["queued"], true);
}

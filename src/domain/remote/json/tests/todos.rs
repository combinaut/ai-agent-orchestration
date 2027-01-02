use super::{HOSTILE, check_rows, decode};
use crate::domain::remote::todo::{self, TodoItem, TodoKind};
use serde_json::json;

const TODO_KIB: usize = 360;

#[test]
fn sixty_four_todos_with_the_longest_fields_fit() {
    let crabs = |count| "🦀".repeat(count);
    let mut snapshot = todo::empty(1);
    let row = TodoItem {
        id: format!("w-{}", "0".repeat(16)),
        title: crabs(todo::MAX_TITLE),
        text: Some(crabs(todo::MAX_TEXT)),
        text_on_mac: false,
        answer: None,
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
    snapshot.share_texts();
    let view = decode(&snapshot, TODO_KIB);
    let rows = view["questions"].as_array().unwrap();
    assert_eq!((rows.len(), &view["omitted"]), (64, &json!(0)));
    let whole = rows.iter().filter(|row| row.get("text").is_some()).count();
    assert_eq!(whole, todo::MAX_TEXT_BYTES / (4 * todo::MAX_TEXT + 2));
}

#[test]
fn todo_counts_dropped_rows_across_sections() {
    let mut snapshot = todo::empty(1);
    let row = TodoItem {
        id: "q".into(),
        title: HOSTILE.repeat(2000),
        text: None,
        text_on_mac: false,
        answer: None,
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
    let view = decode(&snapshot, TODO_KIB);
    check_rows(&view, "questions", 64, &row.title);
    assert_eq!(view["stuck"], json!([]));
    assert_eq!(view["questions"][0]["kind"]["data"]["queued"], true);
}

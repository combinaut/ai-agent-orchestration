use super::*;
use crate::domain::agents::{Groups, Snapshot};
use serde_json::json;

fn popup() -> (App, TempDir) {
    let (mut app, home) = setup(Tab::Sidebar);
    let data: Snapshot = serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a","label":"Demo"},{"workspace_id":"b"},{"workspace_id":"c"},
            {"workspace_id":"one","tokens":{"owner":"a"}},{"workspace_id":"two","tokens":{"owner":"b"}},
            {"workspace_id":"three","tokens":{"owner":"b"}}],
        "panes":[{"workspace_id":"a","pane_id":"1","tokens":{"role":"architect"}},
            {"workspace_id":"b","pane_id":"2","tab_id":"tab","tokens":{"role":"architect"}},
            {"workspace_id":"c","label":"PR::Reviewer","tokens":{"role":"architect"}}],
        "tabs":[{"tab_id":"tab","label":"Architect::Custom::Tools"}],
        "agents":[{"pane_id":"1","name":"demo","terminal_title_stripped":"Architect::Demo"}]
    })).unwrap();
    app.sidebar
        .set(&data, Groups::resolve(&data, Groups::default()), "Text");
    app.notice.clear();
    (app, home)
}

#[test]
fn architect_names_counts_and_display_defaults() {
    let (mut app, _home) = popup();
    insta::assert_snapshot!("order", picture(&mut app, 100, 14));
    type_text(&mut app, "e");
    insta::assert_snapshot!("display", picture(&mut app, 100, 25));
}

#[test]
fn move_and_color_follow_the_architect_across_tabs() {
    let (mut app, _home) = popup();
    type_text(&mut app, "c");
    app.event(&Event::Key(KeyEvent::new(Key::Down, KeyModifiers::SHIFT)));
    type_text(&mut app, "e ");
    burst(&mut app, &[key(Key::Right), key(Key::Left)]);
    let screen = picture(&mut app, 100, 26);
    assert!(screen.contains("3 changes not applied · a Apply"));
    assert!(screen.contains("✓ Index"));
    type_text(&mut app, "e");
    let screen = picture(&mut app, 100, 26);
    assert!(screen.contains("> 1. Architect::Custom::Tools  2 workers"));
    assert!(screen.contains("2. Architect::Demo  1 worker"));
    let rows = app.items(100).0;
    assert_eq!(
        rows[3].line.spans[0].style.fg,
        Some(ratatui::style::Color::Rgb(165, 107, 219))
    );
    assert_eq!(
        rows[2].line.spans[0].style.fg,
        Some(ratatui::style::Color::Rgb(72, 137, 212))
    );
}

#[test]
fn resets_are_tab_local_and_close_prompts_from_models() {
    let (mut app, _home) = popup();
    type_text(&mut app, "c");
    app.visit(Tab::StatusLine);
    type_text(&mut app, " r");
    app.visit(Tab::Models);
    assert!(picture(&mut app, 100, 26).contains("1 change not applied · a Apply"));
    app.event(&key(Key::Esc));
    assert_eq!(app.details(), "Apply changes before closing?");
    app.event(&key(Key::Esc));
    app.visit(Tab::StatusLine);
    type_text(&mut app, " ");
    app.visit(Tab::Sidebar);
    type_text(&mut app, "r");
    assert_eq!(app.sidebar.changes(), 0);
    assert_eq!(app.draft.edits.len(), 1);
}

#[test]
fn preview_follows_time_and_tab_bar_choices_in_short_windows() {
    let (mut app, _home) = popup();
    type_text(&mut app, "e");
    for _ in 0..11 {
        app.event(&key(Key::Down));
    }
    app.event(&key(Key::Enter));
    assert!(picture(&mut app, 90, 9).contains("Fresh 30 min · Idle · Faded at 480 min"));
    for _ in 0..4 {
        app.event(&key(Key::Down));
    }
    type_text(&mut app, "  ");
    for _ in 0..2 {
        burst(&mut app, &[key(Key::Down), key(Key::Char(' '))]);
    }
    assert!(picture(&mut app, 90, 9).contains("Tab bar hidden"));
}

#[test]
fn advanced_explains_the_retired_interpreter() {
    let (mut app, _home) = setup(Tab::Advanced);
    app.index = app
        .visible()
        .iter()
        .position(|r| r.setting.key == "watchers.pr_scope")
        .unwrap();
    assert!(picture(&mut app, 100, 20).contains("Retired · watchers run in orch"));
}

#[test]
fn display_reads_each_saved_choice_and_hides_disabled_bands() {
    let (mut app, _home) = setup(Tab::Sidebar);
    let data: Snapshot = serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a"}],
        "panes":[{"workspace_id":"a","tokens":{"role":"architect"}}]
    }))
    .unwrap();
    let saved: Groups = serde_json::from_value(json!({"options":{
        "label":"Both","icons":"Off","bands":false,"headers":true,"gap":false,"trim":false,
        "marks":false,"animate":false,"hold_done":30,"hold_question":false,"grace":5,
        "fresh":60,"stale":1440,"palette":"Slate","theme":"Dark","path":"Off",
        "branch":false,"extras":false
    }}))
    .unwrap();
    app.sidebar
        .set(&data, Groups::resolve(&data, saved), "Text");
    assert!(!picture(&mut app, 100, 12).contains('▆'));
    type_text(&mut app, "e");
    let screen = picture(&mut app, 100, 26);
    assert!(screen.contains("Index · Worker::Search"));
    let values = screen
        .lines()
        .skip(4)
        .take(19)
        .filter_map(|line| line.get(39..))
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        [
            "Both", "Off", "Off", "On", "Off", "Off", "Off", "Off", "30", "Off", "5", "60", "1440",
            "Slate", "Dark", "Off", "Off", "Off"
        ]
    );
}

#[test]
fn order_labels_merge_pane_fields_and_keep_the_workspace_fallback() {
    let data: Snapshot = serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a","label":"Project"},{"workspace_id":"b","label":"Tools"}],
        "panes":[
            {"workspace_id":"a","pane_id":"1","tokens":{"role":"architect"},"terminal_title":"Architect::Project"},
            {"workspace_id":"b","pane_id":"2","tokens":{"role":"architect"},"name":"First"},
            {"workspace_id":"b","pane_id":"3","tokens":{"role":"architect"}}
        ],
        "agents":[{"pane_id":"1","name":"demo"},{"pane_id":"2","name":"Second"}]
    })).unwrap();
    let names = crate::tui::sidebar::labels::order_labels(&data);
    assert_eq!(names["a"], "Architect::Project");
    assert_eq!(names["b"], "Tools");
}

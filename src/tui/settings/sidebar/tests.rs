use super::*;
use crate::tui::settings::tests::{click, picture, setup};
use crossterm::event::MouseButton;
use serde_json::json;

fn snapshot() -> Snapshot {
    serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a"},{"workspace_id":"b"},{"workspace_id":"c"}],
        "panes":(["a","b","c"].map(|id|json!({"workspace_id":id,"tokens":{"role":"architect"}}))),
        "agents":[{"workspace_id":"a","name":"Architect::A"},{"workspace_id":"c","name":"Architect::C"}]
    })).unwrap()
}

#[test]
fn hidden_architect_keeps_its_slot_and_colour_on_apply() {
    let (mut app, _home) = setup(Page::Order);
    let mut data = snapshot();
    let mut live = Groups::resolve(&data, Groups::default());
    app.sidebar.set(&data, live.clone(), "Text");
    insta::assert_snapshot!("active_architects", picture(&mut app, 94, 16));
    app.event(&click(MouseButton::Left, 26, 4));
    app.sidebar_key(Key::Char('K'));
    app.sidebar_key(Key::Char('J'));
    app.sidebar_key(Key::Char('K'));
    app.sidebar_key(Key::Char('c'));
    app.sidebar.click_colour(1);
    let edits = app.sidebar.edits.as_ref().unwrap();
    edits.merge(&mut live);
    assert_eq!(live.order, ["c", "b", "a"]);
    assert_eq!(live.colors["c"], "Violet");
    assert_eq!(live.colors["b"], "Violet");
    data.agents
        .push(json!({"workspace_id":"b","name":"Architect::B"}));
    app.sidebar.set(&data, Groups::resolve(&data, live), "Text");
    let (rows, _) = app.items(71);
    assert_eq!(rows[2].line.to_string(), "▆ 2. Architect::B");
    assert_eq!(
        rows[2].line.spans[0].style.fg,
        Some(ratatui::style::Color::Rgb(165, 107, 219))
    );
}

#[test]
fn empty_list_leaves_group_colours_selectable() {
    let (mut app, _home) = setup(Page::Order);
    let mut data = snapshot();
    data.agents.clear();
    app.sidebar
        .set(&data, Groups::resolve(&data, Groups::default()), "Text");
    let frame = picture(&mut app, 94, 16);
    assert!(frame.contains("No active architects"));
    assert!(frame.contains("▸ Architect name"));
    app.sidebar_key(Key::Down);
    app.sidebar_key(Key::Down);
    app.sidebar_key(Key::Char('c'));
    assert!(!app.sidebar.picking());
    app.sidebar_key(Key::Enter);
    assert_eq!(app.changes(), 1);
}

use super::*;
use crate::domain::agents::{Groups, Snapshot};
use serde_json::json;

pub(super) fn popup() -> (App, TempDir) {
    let (mut app, home) = setup(Page::Order);
    let data: Snapshot = serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a","label":"Demo"},{"workspace_id":"b"},{"workspace_id":"c"},
            {"workspace_id":"one","tokens":{"owner":"a"}},{"workspace_id":"two","tokens":{"owner":"b"}},
            {"workspace_id":"three","tokens":{"owner":"b"}}],
        "panes":[{"workspace_id":"a","pane_id":"1","tokens":{"role":"architect"}},
            {"workspace_id":"b","pane_id":"2","tab_id":"tab","tokens":{"role":"architect"}},
            {"workspace_id":"c","pane_id":"3","label":"PR::Reviewer","tokens":{"role":"architect"}}],
        "tabs":[{"tab_id":"tab","label":"Architect::Custom::Tools"}],
        "agents":[{"workspace_id":"a","pane_id":"1","name":"demo","terminal_title_stripped":"Architect::Demo"},
            {"workspace_id":"b","pane_id":"2","tab_id":"tab"},{"workspace_id":"c","pane_id":"3"}]
    })).unwrap();
    app.sidebar
        .set(&data, Groups::resolve(&data, Groups::default()), "Text");
    app.notice.clear();
    (app, home)
}

#[test]
fn sidebar_order_survives_navigation_and_marks_its_page() {
    let (mut app, _home) = popup();
    app.event(&key(Key::Down));
    app.event(&Event::Key(KeyEvent::new(Key::Up, KeyModifiers::SHIFT)));
    burst(&mut app, &[key(Key::Tab), key(Key::Down), key(Key::Right)]);
    type_text(&mut app, " ");
    assert_eq!(app.changes(), 2);
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("Order & colours •"));
    assert!(screen.contains("Rows •"));
    burst(
        &mut app,
        &[key(Key::BackTab), key(Key::Up), key(Key::Enter)],
    );
    assert!(app.sidebar_open());
    assert_eq!(app.changes(), 2);
    assert!(picture(&mut app, 94, 28).contains("▸ ▆ 1. Architect::Custom::Tools"));
}

#[test]
fn colour_picker_previews_cancels_and_stages_on_click() {
    let (mut app, _home) = popup();
    type_text(&mut app, "c");
    assert!(picture(&mut app, 100, 20).contains("Blue                       current"));
    app.event(&key(Key::Down));
    let rows = app.items(100).0;
    assert_eq!(
        rows[1].line.spans[1].style.fg,
        Some(ratatui::style::Color::Rgb(165, 107, 219))
    );
    assert_eq!(app.changes(), 0);
    insta::assert_snapshot!("colour_picker", picture(&mut app, 100, 20));
    app.event(&key(Key::Esc));
    assert_eq!(app.changes(), 0);
    type_text(&mut app, "c");
    picture(&mut app, 100, 20);
    app.event(&click(MouseButton::Left, 28, 7));
    assert_eq!(app.changes(), 1);
    burst(&mut app, &[key(Key::Right), key(Key::Left)]);
    assert_eq!(app.changes(), 1);
}

#[test]
fn colour_picker_can_use_a_swatch_selected_for_another_architect() {
    let (mut app, _home) = popup();
    type_text(&mut app, "c");
    burst(&mut app, &[key(Key::Down), key(Key::Down), key(Key::Down)]);
    burst(&mut app, &[key(Key::Enter), key(Key::Down)]);
    type_text(&mut app, "c");
    burst(&mut app, &[key(Key::Up), key(Key::Enter), key(Key::Up)]);
    type_text(&mut app, "c");
    burst(&mut app, &[key(Key::Up), key(Key::Up), key(Key::Up)]);
    app.event(&key(Key::Enter));
    type_text(&mut app, "c");
    let (rows, selected) = app.items(100);
    assert_eq!(selected, 0);
    assert!(
        rows[3]
            .line
            .to_string()
            .contains("Blue                       current")
    );
}

#[test]
fn row_options_have_their_own_page_cursor() {
    let (mut app, _home) = popup();
    burst(
        &mut app,
        &[
            key(Key::Left),
            key(Key::Down),
            key(Key::Right),
            key(Key::Enter),
        ],
    );
    let screen = picture(&mut app, 100, 30);
    assert!(screen.contains("▸ Row label"));
    assert!(screen.contains("Tab"));
    assert_eq!(app.changes(), 1);
}

#[test]
fn display_reads_each_saved_choice_and_hides_disabled_bands() {
    let (mut app, _home) = setup(Page::Order);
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
    assert!(!picture(&mut app, 94, 28).contains('▆'));
    app.visit(Page::Rows);
    let rows = picture(&mut app, 94, 28);
    assert!(rows.contains("Vendor icons                        Off"));
    assert!(rows.contains("Row label                           Both"));
    app.visit(Page::Marks);
    assert!(picture(&mut app, 94, 28).contains("Fade after (minutes)                1440"));
}

#[test]
fn order_uses_the_sidebar_label_and_excludes_workers() {
    let data:Snapshot=serde_json::from_value(json!({
        "workspaces":[{"workspace_id":"a","label":"Project"},{"workspace_id":"b","label":"Tools"}],
        "panes":[{"workspace_id":"a","pane_id":"1","tokens":{"role":"architect"}},{"workspace_id":"b","pane_id":"2","tokens":{"role":"architect"}}],
        "tabs":[{"tab_id":"t","label":"Active"}],
        "agents":[{"workspace_id":"a","pane_id":"1","tab_id":"t","name":"Architect::Project"},{"workspace_id":"b","pane_id":"2","tokens":{"role":"worker"}}]
    })).unwrap();
    let mut groups = Groups::resolve(&data, Groups::default());
    groups.options.insert("label".into(), json!("Both"));
    let names = crate::tui::sidebar::labels::order_labels(&data, &groups);
    assert_eq!(names["a"], "Active · Architect::Project");
    assert!(!names.contains_key("b"));
}

#[test]
fn colour_picker_fits_all_16_at_94x28_and_scrolls_when_small() {
    let (mut app, _home) = popup();
    type_text(&mut app, "c");
    let wide = picture(&mut app, 94, 28);
    for (name, _) in crate::domain::agents::SWATCHES {
        assert!(wide.contains(name), "missing {name} in 94x28:\n{wide}");
    }
    for _ in 0..15 {
        app.event(&key(Key::Down));
    }
    let small = picture(&mut app, 80, 24);
    assert!(small.contains("▸ ▆ Red"), "80x24:\n{small}");
    let narrow = picture(&mut app, 44, 16);
    assert!(narrow.contains("▸ ▆ Red"), "44x16:\n{narrow}");
}
#[test]
fn inactive_apply_is_inert_on_every_page() {
    let (mut app, _home) = setup(Page::Panels);
    for (page, name) in PAGES {
        app.visit(page);
        assert!(!picture(&mut app, 96, 22).contains("a apply"), "{name}");
        app.event(&key(Key::Char('a')));
        assert!(
            app.notice.is_empty() && !app.store.path().exists(),
            "{name}"
        );
    }
}

mod names;

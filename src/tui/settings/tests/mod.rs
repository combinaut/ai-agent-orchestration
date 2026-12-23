use super::*;
use crossterm::event::{
    Event, KeyCode as Key, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{Terminal, backend::TestBackend};

use tempfile::TempDir;

fn status_setup() -> (App, TempDir) {
    let (mut app, home) = setup(Tab::Appearance);
    app.switch_section();
    (app, home)
}

fn setup(tab: Tab) -> (App, TempDir) {
    fixture(tab, true)
}

fn fixture(tab: Tab, default: bool) -> (App, TempDir) {
    let home = tempfile::tempdir().unwrap();
    let store = crate::test_store(&home.path().join("settings.toml"), default);
    let mut app = App::new(store, Draft::default());
    app.visit(tab);
    app.ready();
    (app, home)
}

fn key(code: Key) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
pub(super) fn click(button: MouseButton, column: u16, row: u16) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(button),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}
fn burst(app: &mut App, events: &[Event]) {
    for event in events {
        app.event(event);
    }
}
fn type_text(app: &mut App, s: &str) {
    for c in s.chars() {
        app.event(&key(Key::Char(c)));
    }
}

pub(super) fn picture(app: &mut App, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(usize::from(w))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

mod models;
mod screens;
#[test]
fn text_and_enter_stage_new_value() {
    let (mut app, _home) = setup(Tab::SourceControl);
    burst(
        &mut app,
        &[key(Key::Enter), key(Key::Char('x')), key(Key::Enter)],
    );
    assert_eq!(app.draft.edits["ORCH_PR_AUTHOR"], "x");
    assert!(!app.store.path().exists());
}

#[test]
fn enter_then_interrupt_keeps_confirmed_edit() {
    let (mut app, _home) = setup(Tab::SourceControl);
    burst(
        &mut app,
        &[
            key(Key::Enter),
            key(Key::Char('x')),
            key(Key::Enter),
            Event::Key(KeyEvent::new(Key::Char('c'), KeyModifiers::CONTROL)),
        ],
    );
    assert_eq!(app.draft.edits["ORCH_PR_AUTHOR"], "x");
    assert!(matches!(app.focus, Focus::Browse));
    assert!(app.notice.contains("Press q"));
    type_text(&mut app, "q");
    assert!(matches!(app.focus, Focus::Close));
}

#[test]
fn early_and_late_keys_are_inert() {
    let (mut app, _home) = setup(Tab::Panels);
    app.ready = false;
    type_text(&mut app, " aq");
    assert!(!app.finished());
    app.ready();
    type_text(&mut app, "q a");
    assert!(app.finished());
    assert!(app.draft.edits.is_empty());
}

#[test]
fn outside_click_keeps_editor_and_row() {
    let (mut app, _home) = setup(Tab::SourceControl);
    picture(&mut app, 100, 24);
    burst(
        &mut app,
        &[
            key(Key::Enter),
            click(MouseButton::Left, 2, 0),
            key(Key::Char('q')),
            key(Key::Enter),
        ],
    );
    assert_eq!(app.draft.edits["ORCH_PR_AUTHOR"], "q");
}

#[test]
fn only_left_click_acts_and_second_click_cannot_redirect_choice() {
    let (mut app, _home) = setup(Tab::Panels);
    picture(&mut app, 100, 24);
    burst(
        &mut app,
        &[
            click(MouseButton::Right, 32, 3),
            click(MouseButton::Middle, 32, 3),
        ],
    );
    assert!(matches!(app.focus, Focus::Browse));
    burst(
        &mut app,
        &[
            click(MouseButton::Left, 32, 4),
            click(MouseButton::Left, 32, 5),
            key(Key::Right),
            key(Key::Enter),
        ],
    );
    assert_eq!(app.draft.edits["ORCH_HERDR_TODO_POPUP"], "0");
    assert_eq!(app.draft.edits.len(), 1);
}

#[test]
fn long_choices_wrap_and_last_is_reachable() {
    let (mut app, _home) = setup(Tab::SourceControl);
    app.index = 5;
    app.event(&key(Key::Enter));
    type_text(&mut app, "aa-long-value-that-wraps");
    app.event(&key(Key::Enter));
    type_text(&mut app, "asecond");
    burst(&mut app, &[key(Key::Enter), key(Key::Up)]);
    let first = picture(&mut app, 22, 13);
    assert!(first.contains("a-long-value"));
    app.event(&key(Key::Down));
    let next = picture(&mut app, 22, 13);
    assert!(next.contains("second"));
    assert!(!app.footer().contains("Apply"));
    insta::assert_snapshot!(next);
}

#[test]
fn backspace_keeps_key_order() {
    let (mut app, _home) = setup(Tab::SourceControl);
    burst(
        &mut app,
        &[
            key(Key::Enter),
            key(Key::Char('a')),
            key(Key::Backspace),
            key(Key::Char('b')),
            key(Key::Enter),
        ],
    );
    assert_eq!(app.draft.edits["ORCH_PR_AUTHOR"], "b");
}

mod layout;
mod sidebar_tab;
mod status_preview;
mod writes;

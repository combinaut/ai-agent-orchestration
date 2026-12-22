use super::*;
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

fn next(app: &mut App) {
    app.event(&Event::Key(KeyEvent::new(Key::Enter, KeyModifiers::NONE)));
}

#[test]
fn wizard_step_keys() {
    let mut app = wizard();
    app.ready = true;
    for (page, back, forward) in [
        (Page::Check, Page::Exit, Page::Tools),
        (Page::Tools, Page::Check, Page::Settings),
        (Page::Models(1), Page::Tools, Page::Tools),
        (Page::Settings, Page::Tools, Page::Plan),
        (Page::Plan, Page::Settings, Page::Install),
    ] {
        app.visit(page);
        keys(&mut app, &[Key::Tab]);
        assert!(app.page == page);
        keys(&mut app, &[Key::Esc]);
        assert!(app.page == back);
        app.visit(page);
        app.event(&Event::Key(KeyEvent::new(
            Key::BackTab,
            KeyModifiers::SHIFT,
        )));
        assert!(app.page == back);
        app.visit(page);
        next(&mut app);
        assert!(app.page == forward);
    }
}

#[test]
fn typing_edits_the_selected_setting() {
    let mut app = wizard();
    app.ready = true;
    app.visit(Page::Settings);
    keys(
        &mut app,
        &[
            Key::Backspace,
            Key::Char('q'),
            Key::Char('J'),
            Key::Char('K'),
            Key::Down,
            Key::Char('x'),
            Key::Up,
        ],
    );
    assert_eq!(app.form.fields[0].text, "sleistneqJK");
    assert!(app.form.fields[1].text.ends_with('x'));
    assert_eq!(app.index, 0);
    next(&mut app);
    assert!(app.page == Page::Plan);
}

#[test]
fn model_paths_keep_the_marker() {
    let mut app = wizard();
    app.visit(Page::Models(1));
    app.form.models[1][0] = "/Users/test/model".into();
    assert!(picture(&mut app, 84).contains("~/model ▾"));
}

#[test]
fn buttons_follow_rendered_steps() {
    let mut app = wizard();
    let click = |rect: ratatui::layout::Rect| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: rect.x + 2,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        })
    };
    let check = picture(&mut app, 84);
    assert!(!check.contains("[ ← Back ]") && check.contains("[ Next → ]"));
    app.event(&click(app.buttons.next));
    assert!(app.page == Page::Tools);
    next(&mut app);
    let settings = picture(&mut app, 84);
    assert!(settings.contains("[ ← Back ]") && settings.contains("[ Next → ]"));
    assert!(settings.contains("~/.local/bin/herdr"));
    app.event(&click(app.buttons.back));
    assert!(app.page == Page::Tools);
    next(&mut app);
    next(&mut app);
    app.groups = plan::groups(&[Action::Write("/kit/settings.toml".into())]);
    let plan = picture(&mut app, 84);
    assert!(plan.contains("1 change)") && plan.contains("[ Install → ]"));
    app.event(&click(app.buttons.next));
    assert!(app.page == Page::Install);
}

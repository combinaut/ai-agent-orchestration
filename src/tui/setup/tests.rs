use super::*;
use crate::domain::setup::tools::Detection;
use ratatui::{Terminal, backend::TestBackend};

fn wizard() -> App {
    let detected = Detection {
        codex_model: String::new(),
        found: [true, true, false, false, false],
        author: "sleistner".into(),
        home: "/Users/test".into(),
        bin: "/Users/test/.local/bin/herdr".into(),
        socket: "/tmp/herdr.sock".into(),
        checks: vec![
            "✓ macOS · arm64".into(),
            "✓ git version 2".into(),
            "✓ herdr 0.9.5".into(),
            "○ Sidebar icon font  will install".into(),
        ],
    };
    let form = Form::new("", detected, true).unwrap();
    let actions = [
        Action::Clone("/kit".into()),
        Action::Directory("/skills".into()),
        Action::Link("/skills/demo".into(), "/kit/demo".into()),
        Action::Plugin("/kit/agents-plugin".into()),
        Action::Register("/watcher".into()),
    ];
    let mut app = App::new(form, true, &actions);
    app.finish = rows::finish(true, true, vec![]);
    app
}

fn picture(app: &mut App, w: u16) -> String {
    picture_at(app, w, 18)
}

fn picture_at(app: &mut App, w: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, height)).unwrap();
    terminal.draw(|f| app.draw(f)).unwrap();
    app.ready = true;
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

fn keys(app: &mut App, list: &[Key]) {
    for k in list {
        app.event(&Event::Key(KeyEvent::new(*k, KeyModifiers::NONE)));
    }
}

#[test]
fn mouse_selects_the_model_for_subsequent_input() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = wizard();
    app.visit(Page::Models(1));
    picture(&mut app, 60);
    let row = app.hits[1].0.y;
    let click = |button| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(button),
            column: 2,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    app.event(&click(MouseButton::Right));
    assert_eq!(app.index, 0);
    keys(&mut app, &[Key::Char('x')]);
    app.event(&click(MouseButton::Left));
    keys(&mut app, &[Key::Char('y')]);
    assert!(app.form.models[1][0].ends_with('x'));
    assert!(app.form.models[1][1].ends_with('y'));
    assert_eq!(app.index, 1);
}

#[test]
fn long_models_wrap_and_stay_reachable() {
    let mut app = wizard();
    app.visit(Page::Tools);
    app.form.models[1][1] = "long-model-".repeat(70);
    picture(&mut app, 38);
    keys(&mut app, &[Key::Down; 4]);
    let visible = picture(&mut app, 38);
    assert!(
        visible
            .split_whitespace()
            .collect::<String>()
            .contains("localmodels"),
        "{visible}"
    );
}

#[test]
fn screens() {
    let mut app = wizard();
    for (name, page) in [
        ("Check", Page::Check),
        ("Tools", Page::Tools),
        ("Models", Page::Models(1)),
        ("Settings", Page::Settings),
        ("Plan", Page::Plan),
        ("Install", Page::Install),
        ("Done", Page::Done),
    ] {
        app.visit(page);
        app.current = 2;
        insta::assert_snapshot!(name, picture(&mut app, 84));
    }
}

#[test]
fn ordered_edits_and_quit() {
    let mut app = wizard();
    keys(&mut app, &[Key::Enter]);
    assert!(app.page == Page::Check);
    app.ready = true;
    app.next();
    keys(
        &mut app,
        &[
            Key::Char(' '),
            Key::Down,
            Key::Right,
            Key::Char('a'),
            Key::Backspace,
            Key::Char('z'),
            Key::Enter,
        ],
    );
    app.event(&Event::Key(KeyEvent::new(
        Key::Char('c'),
        KeyModifiers::CONTROL,
    )));
    keys(&mut app, &[Key::Enter, Key::Tab]);
    assert!(app.page == Page::Exit);
    let doc = app.form.render().unwrap().parse::<toml::Table>().unwrap();
    assert_eq!(
        doc["models"]["codex_worker"].as_str(),
        Some("gpt-5.6-terraz")
    );
    assert_eq!(doc["providers"]["enabled"].as_array().unwrap().len(), 2);
}

#[test]
fn expanded_groups_scroll_and_close() {
    let mut app = wizard();
    app.ready = true;
    app.visit(Page::Plan);
    keys(&mut app, &[Key::Right, Key::Down]);
    assert!(picture(&mut app, 35).contains("/kit"));
    keys(&mut app, &[Key::Left, Key::Char('q'), Key::Enter]);
    assert!(!app.groups[0].open);
    assert!(app.page == Page::Exit);
}

mod navigation;

#[test]
fn check_logo_matches_the_readme() {
    let readme = include_str!("../../../README.md");
    let block = readme.strip_prefix("```text\n").unwrap();
    let (logo, _) = block.split_once("\n\n     Coordinator").unwrap();
    assert_eq!(view::LOGO, logo);
}

#[test]
fn logo_fits_only_on_the_check_screen() {
    let mut app = wizard();
    let width = u16::try_from(ratatui::text::Text::from(view::LOGO).width()).unwrap();
    let wide = picture_at(&mut app, width, 25);
    let title = format!("{}\n\nCheck this machine", view::LOGO);
    assert!(wide.contains(&title), "{wide}");
    assert!(!picture_at(&mut app, width - 1, 28).contains("▄▀█"));
    assert!(!picture_at(&mut app, width, 24).contains("▄▀█"));
    app.visit(Page::Tools);
    assert!(!picture_at(&mut app, width, 28).contains("▄▀█"));
}

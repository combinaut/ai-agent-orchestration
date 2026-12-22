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
    let mut app = App::new(form, true, &actions, 64);
    app.finish = rows::next_steps(&app.form, |id| id == "claude");
    app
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
fn screens() {
    let mut app = wizard();
    for (name, stage) in [
        ("Tools", Stage::Ask(0)),
        ("Answer", Stage::Ask(3)),
        ("Pick", Stage::Pick),
        ("Plan", Stage::Plan),
        ("Install", Stage::Install),
        ("Done", Stage::Done),
    ] {
        app.visit(stage);
        app.current = 2;
        insta::assert_snapshot!(name, picture_at(&mut app, 84, 26));
    }
}

#[test]
fn enter_keeps_answers_and_edit_returns_to_plan() {
    let mut app = wizard();
    keys(&mut app, &[Key::Enter]);
    assert!(app.stage == Stage::Ask(0));
    app.ready = true;
    keys(&mut app, &[Key::Enter, Key::Char('q'), Key::Enter]);
    let screen = picture_at(&mut app, 60, 18);
    assert!(screen.contains("✔ PR author: sleistnerq"), "{screen}");
    assert!(!screen.contains("Architect model"));
    keys(&mut app, &[Key::Enter; 6]);
    assert!(app.stage == Stage::Plan);
    keys(
        &mut app,
        &[
            Key::Char('e'),
            Key::Tab,
            Key::Enter,
            Key::Backspace,
            Key::Enter,
        ],
    );
    assert!(app.stage == Stage::Plan);
    assert_eq!(app.form.fields[0].text, "sleistner");
    keys(&mut app, &[Key::Esc, Key::Enter]);
    assert!(app.stage == Stage::Exit);
}

#[test]
fn model_edits_reach_the_rendered_config() {
    let mut app = wizard();
    app.ready = true;
    keys(&mut app, &[Key::Enter; 4]);
    keys(
        &mut app,
        &[Key::Char('x'), Key::Enter, Key::Enter, Key::Char('z')],
    );
    let doc = app.form.render().unwrap().parse::<toml::Table>().unwrap();
    assert_eq!(
        doc["models"]["codex_worker"].as_str(),
        Some("gpt-5.6-terraz")
    );
    assert_eq!(
        doc["models"]["coordinator"].as_str(),
        Some("claude-opus-5-5x")
    );
}

#[test]
fn mouse_toggles_tools_and_picks_answers() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut app = wizard();
    let click = |app: &mut App, index: usize| {
        picture_at(app, 60, 18);
        app.event(&Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
            row: app.hits[index].0.y,
            modifiers: KeyModifiers::NONE,
        }));
    };
    click(&mut app, 0);
    assert!(app.form.enabled[0]);
    click(&mut app, 1);
    assert!(!app.form.enabled[1]);
    keys(&mut app, &[Key::Enter; 6]);
    keys(&mut app, &[Key::Char('e')]);
    click(&mut app, 1);
    assert!(app.stage == Stage::Edit(1));
}

#[test]
fn long_answers_keep_the_plan_visible() {
    let mut app = wizard();
    app.form.models[1][1] = "long-model-".repeat(70);
    app.visit(Stage::Plan);
    let visible = picture_at(&mut app, 38, 18);
    assert!(
        visible.contains("Plan:") && visible.contains("install"),
        "{visible}"
    );
}

#[test]
fn logo_matches_the_readme() {
    let readme = include_str!("../../../README.md");
    let block = readme.strip_prefix("```text\n").unwrap();
    let (logo, _) = block.split_once("\n\n     Coordinator").unwrap();
    assert_eq!(view::LOGO, logo);
}

#[test]
fn logo_follows_terminal_width_through_the_plan() {
    let mut app = wizard();
    let width = u16::try_from(ratatui::text::Text::from(view::LOGO).width()).unwrap();
    for stage in [Stage::Ask(0), Stage::Ask(3), Stage::Plan] {
        app.visit(stage);
        assert!(picture_at(&mut app, width, 28).contains(view::LOGO));
        assert!(!picture_at(&mut app, width - 1, 28).contains("▄▀█"));
    }
}

#[test]
fn next_steps_only_offer_missing_logins_for_enabled_tools() {
    let mut app = wizard();
    app.form.enabled[2] = true;
    let steps = rows::next_steps(&app.form, |id| id == "codex");
    assert_eq!(
        steps,
        [
            "Next steps",
            "claude auth login",
            "✔ Codex signed in",
            "agy login",
            "herdr",
            "claude",
            "/coordinate",
            ""
        ]
    );
}

mod layout;

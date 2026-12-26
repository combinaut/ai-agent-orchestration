use super::*;
use crate::domain::setup::tools::Detection;
use ratatui::{Terminal, backend::TestBackend};

mod herdr;
mod overflow;

fn wizard() -> App {
    configured_wizard("", true)
}

pub(super) fn configured_wizard(config: &str, first: bool) -> App {
    let detected = Detection {
        codex_model: String::new(),
        found: [true, true, false, false, false],
        author: "sleistner".into(),
        home: "/Users/test".into(),
        bin: "/Users/test/.local/bin/herdr".into(),
        socket: "/tmp/herdr.sock".into(),
        checks: vec![
            "✔ macOS · arm64".into(),
            "✔ git version 2".into(),
            "✔ herdr 0.9.5".into(),
            "○ Sidebar icon font  will install".into(),
        ],
    };
    let form = Form::new(config, detected, first).unwrap();
    let actions = [
        Action::Clone("/kit".into()),
        Action::Directory("/skills".into()),
        Action::Link("/skills/demo".into(), "/kit/demo".into()),
        Action::Plugin("/kit/agents-plugin".into()),
        Action::Register("/watcher".into()),
    ];
    let mut app = App::new(form, &actions, 64);
    app.logins = rows::missing_logins(&app.form, |id| id == "claude", true);
    let checks = sample_done_checks(true);
    app.finish = rows::done_rows(&checks, &app.logins, false);
    app
}

fn sample_done_checks(gh_ok: bool) -> Vec<crate::external::doctor::DoneCheck> {
    use crate::external::doctor::DoneCheck;
    vec![
        DoneCheck::good(format!("orch {} installed", env!("CARGO_PKG_VERSION"))),
        DoneCheck::good("Herdr reloaded · sidebar on"),
        DoneCheck::good("Claude Code signed in"),
        DoneCheck::good("Hooks and skills in place"),
        if gh_ok {
            DoneCheck::good("Watchers can reach GitHub")
        } else {
            DoneCheck::pending(
                "GitHub: not signed in yet, the PR watchers need it. Enter signs you in",
            )
        },
    ]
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
fn input_waits_for_the_first_frame() {
    let mut app = wizard();
    keys(&mut app, &[Key::Enter]);
    assert!(app.stage == Stage::Ask(0));
}

#[test]
fn pick_list_moves_and_picks() {
    let mut app = wizard();
    app.ready = true;
    keys(&mut app, &[Key::Enter, Key::Down, Key::Enter]);
    let doc = app.form.render().unwrap().parse::<toml::Table>().unwrap();
    assert_eq!(
        doc["models"]["coordinator"].as_str(),
        Some("claude-fable-5-2")
    );
    assert_eq!(doc["models"]["codex_worker"].as_str(), Some("gpt-6.2-sol"));
}

#[test]
fn other_empty_returns_to_list_and_non_empty_saves() {
    let mut app = wizard();
    app.ready = true;
    keys(&mut app, &[Key::Enter]);
    keys(&mut app, &[Key::Down; 5]);
    keys(&mut app, &[Key::Enter]);
    assert!(app.other.is_some());
    keys(&mut app, &[Key::Enter]);
    assert!(app.other.is_none());
    assert!(app.active() == Some(Question::Model(0, 0)));
    assert_eq!(app.form.models[0][0], "claude-opus-5-6");

    keys(&mut app, &[Key::Down; 5]);
    keys(&mut app, &[Key::Enter]);
    for bad in ["my model", "model;rm", "$(id)"] {
        app.other = Some(bad.into());
        keys(&mut app, &[Key::Enter]);
        assert!(app.active() == Some(Question::Model(0, 0)));
        assert_ne!(app.error, "");
    }
    app.other = Some(String::new());
    keys(&mut app, &[Key::Char('x'), Key::Char('y'), Key::Enter]);
    assert!(app.other.is_none());
    assert_eq!(app.form.models[0][0], "xy");
}

#[test]
fn mouse_toggles_tools() {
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

mod layout;
mod walkthrough;

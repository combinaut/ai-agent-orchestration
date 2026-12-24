use super::super::tests::{click, picture};
use super::*;
use crate::domain::{doctor::Finding, setup::Repair};
use crossterm::event::{KeyCode as Key, MouseButton};
use std::fs;

fn check(name: &str, result: Finding) -> Check {
    Check {
        name: name.into(),
        hint: String::new(),
        result,
    }
}

fn model() -> Check {
    check(
        "claude models",
        Finding {
            changes: vec![Change {
                key: "models.architect",
                current: "claude-opus-5-6".into(),
                model: "claude-opus-6".into(),
            }],
            ..Finding::bad("A newer model is available.")
        },
    )
}

fn fixture() -> (App, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("coordinator/watchers");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("coordinator-feed.monitor"),
        format!("1 0 0 0 {}\n", std::process::id()),
    )
    .unwrap();
    let mut app = App::new(
        crate::test_store(&home.path().join("settings.toml"), true),
        super::super::Draft::default(),
    );
    app.visit(Page::Doctor);
    app.side = super::super::Side::Page;
    app.ready();
    let (send, recv) = sync_channel(3);
    app.doctor.job = Some(recv);
    send.send(check("Settings", Finding::good("Settings resolve.")))
        .unwrap();
    send.send(model()).unwrap();
    send.send(check(
        "Watchers",
        Finding::bad("Missing heartbeat.").with_repair(Repair::Watchers),
    ))
    .unwrap();
    drop(send);
    app.doctor.poll();
    (app, home)
}

#[test]
fn problems_first_and_fix_all_preview() {
    let (mut app, _home) = fixture();
    insta::assert_snapshot!("problems", picture(&mut app, 96, 18));
    app.browse(Key::Char('f')).unwrap();
    app.browse(Key::Enter).unwrap();
    assert!(app.doctor.mode == Mode::Preview);
    insta::assert_snapshot!("fix_all", picture(&mut app, 96, 18));
    app.browse(Key::Esc).unwrap();
    assert!(app.doctor.mode == Mode::Overview);
    assert!(!app.store.path().exists());
    assert!(app.doctor.process.is_none());
}

fn click_action(app: &mut App, mouse: MouseButton, button: Button) {
    picture(app, 96, 18);
    let rect = app
        .hits
        .iter()
        .find_map(|&(rect, hit)| match hit {
            super::super::Hit::Doctor(action) if action == button => Some(rect),
            _ => None,
        })
        .unwrap();
    app.event(&click(mouse, rect.x, rect.y));
}

#[test]
fn mouse_targets_only_the_visible_action() {
    let (mut app, _home) = fixture();
    click_action(&mut app, MouseButton::Right, Button::Fix(0));
    assert!(app.doctor.mode == Mode::Overview);
    click_action(&mut app, MouseButton::Left, Button::Fix(0));
    let preview = picture(&mut app, 96, 18);
    assert!(preview.contains("watcher services") && preview.contains("models.architect"));
    click_action(&mut app, MouseButton::Left, Button::Cancel);
    assert!(app.doctor.mode == Mode::Overview);
    click_action(&mut app, MouseButton::Left, Button::Fix(1));
    let single = picture(&mut app, 96, 18);
    assert!(!single.contains("watcher services") && single.contains("models.architect"));
    assert!(!app.store.path().exists());
    click_action(&mut app, MouseButton::Left, Button::Run);
    assert!(
        fs::read_to_string(app.store.path())
            .unwrap()
            .contains("claude-opus-6")
    );
    assert!(app.draft.edits.is_empty());
}

#[test]
fn stale_change_fails_and_next_model_is_saved() {
    let (mut app, _home) = fixture();
    app.doctor.checks.truncate(1);
    let mut stale = model();
    stale.result.changes[0].current = "outdated".into();
    app.doctor.checks.insert(0, stale);
    app.browse(Key::Char('a')).unwrap();
    app.browse(Key::Enter).unwrap();
    picture(&mut app, 100, 18);
    assert!(!app.store.path().exists());
    app.browse(Key::Enter).unwrap();
    let log = picture(&mut app, 100, 18);
    assert!(
        log.contains("changed since diagnosis") && log.contains("Saved models.architect"),
        "{log}"
    );
}

#[test]
fn keyboard_row_cancel_and_confirm_preserves_other_edits() {
    let (mut app, _home) = fixture();
    app.draft.edits.insert("ORCH_PR_AUTHOR", "unsaved".into());
    for confirm in [false, true] {
        app.browse(Key::Down).unwrap();
        app.browse(Key::Enter).unwrap();
        picture(&mut app, 80, 12);
        app.browse(if confirm { Key::Enter } else { Key::Esc })
            .unwrap();
        assert_eq!(app.store.path().exists(), confirm);
    }
    assert_eq!(app.draft.edits["ORCH_PR_AUTHOR"], "unsaved");
    assert!(
        !fs::read_to_string(app.store.path())
            .unwrap()
            .contains("unsaved")
    );
}

#[test]
fn doctor_shows_apply_and_saves_on_close() {
    let (mut app, _home) = fixture();
    app.visit(Page::Panels);
    app.browse(Key::Char(' ')).unwrap();
    app.visit(Page::Doctor);
    let screen = picture(&mut app, 96, 16);
    assert!(screen.contains("1 change not applied") && screen.contains("a apply"));
    assert!(screen.contains("Enter fix · f fix all"));
    insta::assert_snapshot!("pending", screen);
    app.browse(Key::Esc).unwrap();
    app.event(&crossterm::event::Event::Key(Key::Char('a').into()));
    assert!(app.finished() && app.store.path().is_file());
}

#[test]
fn wrapped_entries_scroll_highlight_click_and_filter() {
    let (mut app, _home) = fixture();
    let checks = [
        ("Watchers", "Restart the missing or stale watchers (context, workers, hog, balance, host, audit, pulls, todo, answers, inbox)."),
        ("Bindings", "12 stale or invalid bindings. Ask their owners to rebind."),
        ("Herdr Codex integration", "Herdr's Codex integration is missing. Codex workers get no warning when their memory is full."),
        ("Install", "This copy is on branch trial, not main, so it cannot be updated here."),
        ("codex models", "models.codex_worker → gpt-6.1-terra (the CLI names this successor). models.codex_smart → gpt-6.2-sol (newer listed generation in the tier)."),
        ("claude version", "Verify the claude installation, updater and release source. (ValueError)"),
    ];
    app.doctor.checks = checks
        .into_iter()
        .map(|(n, m)| check(n, Finding::bad(m).with_repair(Repair::Watchers)))
        .chain([check("Settings", Finding::good("Settings resolve."))])
        .collect();
    for width in [94u16, 80, 44] {
        let screen = picture(&mut app, width, 24);
        let prefix = if width < 72 { 0 } else { 23 };
        for line in screen.lines().filter(|l| l.contains("watchers (") || l.contains("answers,") || l.contains("Ask their")) {
            let page = &line[line.char_indices().nth(prefix).map_or(0, |(i, _)| i)..];
            assert!(page.starts_with("   ") && !page.starts_with("    "), "{width}: {page:?}");
            assert!(page.chars().count() < usize::from(width) - prefix, "{width}: {page:?}");
        }
    }
    for _ in 0..6 {
        app.browse(Key::Down).unwrap();
    }
    let scrolled = picture(&mut app, 80, 14);
    assert!(scrolled.contains("▸ claude version") && scrolled.contains("(ValueError)"), "{scrolled}");
    click_action(&mut app, MouseButton::Left, Button::Fix(6));
    assert!(app.doctor.mode == Mode::Preview);
    app.browse(Key::Esc).unwrap();
    app.browse(Key::Char('/')).unwrap();
    assert!(app.query.is_some());
    app.event(&crossterm::event::Event::Key(Key::Esc.into()));
    assert!(app.doctor_open());
}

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
    app.visit(Tab::Doctor);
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
    insta::assert_snapshot!("problems", picture(&mut app, 96, 12));
    app.browse(Key::Char('f')).unwrap();
    app.browse(Key::Enter).unwrap();
    assert!(app.doctor.mode == Mode::Preview);
    insta::assert_snapshot!("fix_all", picture(&mut app, 96, 12));
    app.browse(Key::Esc).unwrap();
    assert!(app.doctor.mode == Mode::Overview);
    assert!(!app.store.path().exists());
    assert!(app.doctor.process.is_none());
}

#[test]
fn mouse_targets_only_the_visible_action() {
    let (mut app, _home) = fixture();
    picture(&mut app, 96, 12);
    app.event(&click(MouseButton::Right, 31, 3));
    assert!(app.doctor.mode == Mode::Overview);
    app.event(&click(MouseButton::Left, 31, 3));
    let preview = picture(&mut app, 96, 12);
    assert!(preview.contains("watcher services") && preview.contains("models.architect"));
    app.event(&click(MouseButton::Left, 13, 8));
    assert!(app.doctor.mode == Mode::Overview);
    picture(&mut app, 96, 12);
    app.event(&click(MouseButton::Left, 31, 4));
    let single = picture(&mut app, 96, 12);
    assert!(!single.contains("watcher services") && single.contains("models.architect"));
    assert!(!app.store.path().exists());
    app.event(&click(MouseButton::Left, 3, 8));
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
    picture(&mut app, 100, 12);
    assert!(!app.store.path().exists());
    app.browse(Key::Enter).unwrap();
    let log = picture(&mut app, 100, 12);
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
    app.visit(Tab::Panels);
    app.browse(Key::Char(' ')).unwrap();
    app.visit(Tab::Doctor);
    let screen = picture(&mut app, 96, 16);
    assert!(screen.contains("1 change not applied") && screen.contains("[ a apply ]"));
    assert!(screen.contains("Enter fix · f fix all"));
    insta::assert_snapshot!("pending", screen);
    app.browse(Key::Char('q')).unwrap();
    app.event(&crossterm::event::Event::Key(Key::Char('a').into()));
    assert!(app.finished() && app.store.path().is_file());
}

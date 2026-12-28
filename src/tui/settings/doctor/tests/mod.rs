use super::super::tests::{click, picture};
use super::*;
use crate::domain::{doctor::Finding, setup::Repair};
use crossterm::event::{KeyCode as Key, MouseButton};
use std::fs;

mod frames;
mod results;
mod wrap;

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
    stale.name = "codex models".into();
    stale.result.changes[0].current = "outdated".into();
    app.doctor.checks.insert(0, stale);
    app.browse(Key::Char('f')).unwrap();
    picture(&mut app, 100, 18);
    assert!(!app.store.path().exists());
    app.browse(Key::Enter).unwrap();
    app.doctor.log = Some("link\tfrom\tto".into());
    let result = picture(&mut app, 100, 18);
    assert!(result.contains("1 fixed, 1 failed."), "{result}");
    app.browse(Key::Char('l')).unwrap();
    let log = picture(&mut app, 100, 18);
    assert!(log.contains("link from to"), "{log}");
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
        app.browse(Key::Enter).unwrap();
        picture(&mut app, 80, 12);
        app.doctor.plan.last_enter =
            std::time::Instant::now().checked_sub(std::time::Duration::from_secs(1));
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
    assert!(screen.contains("Enter fix") && screen.contains("f fix all"));
    insta::assert_snapshot!("pending", screen);
    app.browse(Key::Esc).unwrap();
    app.event(&crossterm::event::Event::Key(Key::Char('a').into()));
    assert!(app.finished() && app.store.path().is_file());
}

#[test]
fn repeated_enter_keeps_the_preview_open() {
    use crossterm::event::{Event, KeyEvent, KeyEventKind};
    let (mut app, _home) = fixture();
    app.browse(Key::Enter).unwrap();
    picture(&mut app, 80, 12);
    app.browse(Key::Enter).unwrap();
    assert!(app.doctor.mode == Mode::Preview);
    assert!(picture(&mut app, 80, 12).contains("Pause, then press Enter again"));
    app.doctor.plan.last_enter =
        std::time::Instant::now().checked_sub(std::time::Duration::from_secs(1));
    let mut repeat = KeyEvent::from(Key::Enter);
    repeat.kind = KeyEventKind::Repeat;
    app.event(&Event::Key(repeat));
    assert!(!app.store.path().exists());
    app.browse(Key::Enter).unwrap();
    assert!(app.store.path().exists());
}

#[test]
fn missing_coordinator_requires_running_the_fix_again() {
    let (mut app, home) = fixture();
    fs::remove_file(
        home.path()
            .join("coordinator/watchers/coordinator-feed.monitor"),
    )
    .unwrap();
    app.doctor.checks.truncate(1);
    app.browse(Key::Char('f')).unwrap();
    picture(&mut app, 80, 12);
    app.browse(Key::Enter).unwrap();
    assert!(
        app.doctor.report[0]
            .text
            .contains("Start the Coordinator, then run this fix again.")
    );
}

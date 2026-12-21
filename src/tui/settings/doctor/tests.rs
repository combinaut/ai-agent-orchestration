use super::*;
use crate::domain::doctor::Finding;
fn finding() -> Check {
    Check {
        name: "herdr version".into(),
        hint: String::new(),
        result: Finding {
            command: vec!["/bin/herdr".into(), "update".into(), "--handoff".into()],
            changes: vec![Change {
                key: "models.architect",
                current: "claude-opus-5-5".into(),
                model: "claude-opus-6".into(),
            }],
            ..Finding::bad("1.0.0 → 1.0.1.")
        },
    }
}
#[test]
fn preview_requires_confirmation() {
    let mut panel = Panel {
        checks: vec![finding()],
        ..Panel::default()
    };
    panel.action(Key::Char('u')).unwrap();
    assert!(panel.mode == Mode::Preview);
    assert!(panel.process.is_none());
    panel.action(Key::Esc).unwrap();
    assert!(panel.mode == Mode::Overview);
    assert_eq!(panel.commands().count(), 1);
}
#[test]
fn confirms_only_the_diagnosed_model() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.toml");
    let mut app = App::new(
        crate::test_store(&path, true),
        super::super::Draft::default(),
    );
    app.visit(Tab::Doctor);
    app.doctor.checks.push(finding());
    app.browse(Key::Char('m')).unwrap();
    assert!(app.draft.edits.is_empty());
    app.browse(Key::Enter).unwrap();
    assert_eq!(app.draft.edits["ORCH_ARCHITECT_MODEL"], "claude-opus-6");
    assert!(!path.exists());
    app.browse(Key::Char('m')).unwrap();
    app.browse(Key::Enter).unwrap();
    assert!(app.notice.contains("changed since diagnosis"));
}

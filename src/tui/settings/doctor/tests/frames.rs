use super::*;
use crate::domain::doctor::Cleanup;

const CLONE: &str = "/projects/combinaut-staging-infrastructure";

fn problems() -> Vec<Check> {
    let worktrees = Finding {
        cleanup: vec![Cleanup::Prune {
            clone: CLONE.into(),
            count: 4,
            fingerprint: String::new(),
        }],
        ..Finding::bad("Missing worktrees")
    };
    let bindings = Finding {
        cleanup: vec![Cleanup::Retire {
            name: "architect-demo.json".into(),
            fingerprint: String::new(),
        }],
        ..Finding::bad("Dead binding")
    };
    vec![
        check("Worktrees", worktrees),
        check("Bindings", bindings),
        model(),
        check("GitHub sign-in", Finding::bad("Run gh auth login.")),
    ]
}

#[test]
fn doctor_frames() {
    for width in [80, 120] {
        let (mut app, _home) = fixture();
        app.doctor.checks = problems();
        let screen = picture(&mut app, width, 22);
        assert!(screen.contains(CLONE), "{screen}");
        insta::assert_snapshot!(format!("problems_{width}"), screen);
        app.browse(Key::Char('f')).unwrap();
        insta::assert_snapshot!(format!("confirm_{width}"), picture(&mut app, width, 22));
        app.doctor.enter(Mode::Log);
        app.doctor.report = vec![
            "Saved models.architect → claude-opus-6".into(),
            format!("Pruned 4 records in {CLONE}"),
            "Retired architect-demo.json to bindings/retired".into(),
            "Fixes finished.".into(),
        ];
        insta::assert_snapshot!(format!("result_{width}"), picture(&mut app, width, 22));
    }
}

#[test]
fn scroll_long_problem_and_preview_from_top() {
    let (mut app, _home) = fixture();
    app.doctor.checks = problems();
    app.doctor.checks[0].result.cleanup = (1..=20)
        .map(|i| Cleanup::Prune {
            clone: format!("{CLONE}-{i}"),
            count: 1,
            fingerprint: String::new(),
        })
        .collect();
    assert!(picture(&mut app, 80, 12).contains("↓ more"));
    app.browse(Key::PageDown).unwrap();
    assert!(picture(&mut app, 80, 12).contains("↑ earlier"));
    app.browse(Key::PageUp).unwrap();
    assert!(!picture(&mut app, 80, 12).contains("↑ earlier"));
    app.browse(Key::Enter).unwrap();
    let preview = picture(&mut app, 80, 12);
    assert!(
        preview.contains("Run 1 fix") && preview.contains("infrastructure-1"),
        "{preview}"
    );
    assert!(preview.contains("↓ more") && !preview.contains("↑ earlier"));
    app.browse(Key::PageDown).unwrap();
    assert!(picture(&mut app, 80, 12).contains("↑ earlier"));
    app.browse(Key::Esc).unwrap();
    app.browse(Key::Down).unwrap();
    app.browse(Key::Enter).unwrap();
    let single = picture(&mut app, 80, 12);
    assert!(single.contains("architect-demo.json") && !single.contains(CLONE));
}

#[test]
fn selection_click_and_footer_act_on_the_same_row() {
    let (mut app, _home) = fixture();
    app.doctor.checks = problems();
    click_action(&mut app, MouseButton::Left, Button::Select(2));
    assert!(app.doctor.mode == Mode::Overview);
    click_action(&mut app, MouseButton::Left, Button::Fix(2));
    assert!(picture(&mut app, 96, 18).contains("architect-demo.json"));
}

use super::*;
use crate::domain::doctor::Cleanup;

pub(super) const CLONE: &str = "/projects/combinaut-staging-infrastructure";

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
        app.doctor.enter(Mode::Result);
        app.doctor.report = vec![result::Step::saved(
            "Claude models".into(),
            Ok("Saved models.architect → claude-opus-6".into()),
        )];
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

#[test]
fn preview_shows_versions_and_schedules_handoff_last() {
    use crate::domain::doctor::version::compare;
    let (mut app, _home) = fixture();
    let update =
        |tool: &str, args: Vec<String>| check(tool, compare(tool, "1.2.3", "1.3.0", args).unwrap());
    app.doctor.checks = vec![
        update(
            "herdr",
            vec!["/bin/herdr".into(), "update".into(), "--handoff".into()],
        ),
        update("codex", vec!["/bin/codex".into(), "update".into()]),
        check(
            "Watchers",
            Finding::bad("Missing heartbeat").with_repair(Repair::Watchers),
        ),
    ];
    app.browse(Key::Char('f')).unwrap();
    let screen = picture(&mut app, 80, 22);
    assert_eq!(screen.matches("1.2.3 → 1.3.0").count(), 2);
    assert!(screen.contains("Herdr runs last"));
    insta::assert_snapshot!("handoff_80", screen);
    assert_eq!(app.doctor.plan.commands[0][0], "/bin/codex");
    assert_eq!(app.doctor.plan.commands[1][0], "setup");
    assert_eq!(app.doctor.plan.commands[2][0], "/bin/herdr");
}

#[test]
fn aligned_headings_and_long_worktree_paths() {
    let mut checks = problems();
    let clone =
        "/Users/example/.herdr/worktrees/combinaut-staging-infrastructure/feature".to_owned();
    let Cleanup::Prune { clone: path, .. } = &mut checks[0].result.cleanup[0] else {
        panic!("prune")
    };
    *path = clone;
    checks.push(check("Settings", Finding::good("Settings resolve.")));
    for (width, height) in [(94, 28), (80, 30)] {
        let (mut app, _home) = fixture();
        app.doctor.checks.clone_from(&checks);
        let screen = picture(&mut app, width, height);
        assert!(
            screen.contains("combinaut-staging-infrastructure"),
            "{screen}"
        );
        assert!(
            ["Problems", "Needs you", "Passed"]
                .iter()
                .all(|title| screen.contains(&format!("│   {title}"))),
            "{screen}"
        );
        insta::assert_snapshot!(format!("overview_{width}"), screen);
        app.browse(Key::Char('f')).unwrap();
        let preview = picture(&mut app, width, height);
        assert!(
            preview.contains("combinaut-staging-infrastructure"),
            "{preview}"
        );
        insta::assert_snapshot!(format!("preview_{width}"), preview);
    }
}

#[test]
fn passed_checks_have_no_problems_heading() {
    for (width, height) in [(94, 28), (80, 30)] {
        let (mut app, _home) = fixture();
        app.doctor.checks = vec![
            check(
                "Settings",
                Finding::good("Settings resolve and enabled families have their required models."),
            ),
            check(
                "Watchers",
                Finding::good("Configured producer heartbeats are fresh."),
            ),
        ];
        let screen = picture(&mut app, width, height);
        assert!(screen.contains("✓ All 2 checks passed"));
        insta::assert_snapshot!(format!("passed_{width}"), screen);
    }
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

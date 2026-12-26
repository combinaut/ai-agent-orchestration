use super::*;
use crate::external::doctor::DoneCheck;

#[test]
fn growing_the_window_shows_every_tool() {
    let mut app = wizard();
    app.list.select(Some(4));
    picture_at(&mut app, 40, 15);
    let frame = picture_at(&mut app, 80, 24);
    assert!(frame.contains("Claude Code"), "{frame}");
}

#[test]
fn done_with_all_warnings_scrolls_above_fixed_actions() {
    let mut app = wizard();
    app.form.enabled.fill(true);
    app.finish = warning_rows(&app);
    app.visit(Stage::Done);

    let first = picture_at(&mut app, 80, 24);
    assert!(
        first.contains("Setup finished with watcher service errors"),
        "{first}"
    );
    assert!(
        first.ends_with("  Enter start · Esc quit    ↑↓ scroll"),
        "{first}"
    );
    keys(&mut app, &[Key::Down; 24]);
    let last = picture_at(&mut app, 80, 24);
    assert!(
        last.contains("Change settings any time: orch setup"),
        "{last}"
    );
    assert!(
        last.contains("Could not register watcher service: context"),
        "{last}"
    );
    assert!(
        last.ends_with("  Enter start · Esc quit    ↑↓ scroll"),
        "{last}"
    );
    keys(&mut app, &[Key::Up; 24]);
    assert_eq!(picture_at(&mut app, 80, 24), first);
}

fn warning_rows(app: &App) -> Vec<String> {
    let checks = [
        DoneCheck::installed(),
        DoneCheck::bad(
            "Herdr sidebar plugin is not active",
            "Run `herdr server reload-config` or restart Herdr.",
        ),
        DoneCheck::bad(
            "Hooks and skills need attention",
            "Set the missing models on the Models tab (models.codex_worker, models.codex_smart).",
        ),
        DoneCheck::pending(
            "GitHub: not signed in yet, the PR watchers need it. Enter signs you in",
        ),
    ];
    let logins = rows::missing_logins(&app.form, |_| false, false);
    let mut finish = rows::done_rows(&checks, &logins, true);
    finish[0] = "Setup finished with watcher service errors".into();
    finish.insert(1, "Backup: /tmp/setup/.orch/backups/20261223233000".into());
    finish.insert(
        2,
        "Set watchers.service = false to run without services.".into(),
    );
    finish.extend([
        "Enter also opens Antigravity's first-run terms and privacy choices.".into(),
        "Open chrome://extensions to load the PR tabs extension.".into(),
        "Could not register watcher service: context".into(),
    ]);
    finish
}

#[test]
fn hidden_tools_are_counted() {
    let mut app = wizard();
    let frame = picture_at(&mut app, 40, 15);
    assert!(frame.contains("↓") && frame.contains("more"), "{frame}");
    keys(&mut app, &[Key::Tab; 4]);
    let frame = picture_at(&mut app, 40, 15);
    assert!(frame.contains("↑") && frame.contains("pi"), "{frame}");
}

#[test]
fn tool_hit_regions_match_visible_rows() {
    let mut app = wizard();
    for _ in 0..5 {
        let frame = picture_at(&mut app, 40, 15);
        assert_eq!(
            app.hits.iter().any(|(_, i)| *i == 4),
            frame.contains("pi"),
            "{frame}"
        );
        keys(&mut app, &[Key::Tab]);
    }
}

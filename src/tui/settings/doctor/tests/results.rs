use super::frames::CLONE;
use super::*;
use std::fmt::Write;
#[test]
fn worktree_results() {
    for (width, height) in [(94, 28), (80, 30)] {
        let (mut app, _home) = fixture();
        app.doctor.enter(Mode::Result);
        let mut log = String::new();
        for (path, count) in [
            ("/projects/ai-agent-orchestration", 3),
            (CLONE, 4),
            ("/projects/sparkle", 1),
        ] {
            let args = vec!["prune".into(), path.into(), "a".repeat(64)];
            app.doctor
                .report
                .push(result::Step::command("Worktrees", &args, "Prune"));
            write!(
                log,
                "Running prune {path}\nPruned {count} records in {path}\nCompleted prune {path}\n"
            )
            .unwrap();
        }
        app.doctor.log = Some(log.clone());
        app.doctor.update_steps();
        insta::assert_snapshot!(format!("removed_{width}"), picture(&mut app, width, height));
        check_log(&mut app, width, height);
        let args = vec!["setup".into(), "watchers".into()];
        app.doctor
            .report
            .push(result::Step::command("Watchers", &args, "Restart watchers"));
        app.doctor.log = Some(format!(
            "{log}Running setup watchers\nsetup watchers failed: Permission denied\nFailed fixes:\nsetup watchers failed: Permission denied\n"
        ));
        app.doctor.update_steps();
        insta::assert_snapshot!(format!("failed_{width}"), picture(&mut app, width, height));
    }
}
#[test]
fn duplicate_folder_names_keep_their_paths() {
    let (mut app, _home) = fixture();
    app.doctor.enter(Mode::Result);
    let mut log = String::new();
    for path in ["/a/sparkle", "/b/sparkle"] {
        let args = vec!["prune".into(), path.into(), "a".repeat(64)];
        app.doctor
            .report
            .push(result::Step::command("Worktrees", &args, "Prune"));
        write!(
            log,
            "Running prune {path}\nPruned 1 records in {path}\nCompleted prune {path}\n"
        )
        .unwrap();
    }
    app.doctor.log = Some(log);
    app.doctor.update_steps();
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("/a/sparkle") && screen.contains("/b/sparkle"));
}

fn check_log(app: &mut App, width: u16, height: u16) {
    app.browse(Key::Char('l')).unwrap();
    let raw = picture(app, width, height);
    assert!(raw.contains("Completed prune") && !raw.contains("old entries removed"));
    app.browse(Key::Esc).unwrap();
}

#[test]
fn active_step_and_raw_log_are_separate() {
    let (mut app, _home) = fixture();
    app.doctor.enter(Mode::Result);
    let args = vec!["setup".into(), "watchers".into()];
    app.doctor
        .report
        .push(result::Step::command("Watchers", &args, "Restart watchers"));
    app.doctor.log = Some("Running setup watchers\n".into());
    app.doctor.update_steps();
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("Running Watchers") && !screen.contains("Running setup"));
    app.doctor.log =
        Some("Running setup watchers\nCompleted setup watchers\nUpdates finished.\n".into());
    app.doctor.update_steps();
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("Done. 1 problem fixed.") && !screen.contains("Updates finished."));
}

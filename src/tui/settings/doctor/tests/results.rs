use super::frames::CLONE;
use super::*;
use batch::{Event, Record};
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
        app.doctor.log = Some(log);
        app.doctor.update_steps(pruned(&[3, 4, 1]));
        insta::assert_snapshot!(format!("removed_{width}"), picture(&mut app, width, height));
        check_log(&mut app, width, height);
        fail_watchers(&mut app);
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
    app.doctor.update_steps(pruned(&[1, 1]));
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("/a/sparkle") && screen.contains("/b/sparkle"));
}

fn fail_watchers(app: &mut App) {
    let args = vec!["setup".into(), "watchers".into()];
    app.doctor
        .report
        .push(result::Step::command("Watchers", &args, "Restart watchers"));
    app.doctor
        .update_steps(vec![failed(3, "Permission denied")]);
}

fn failed(index: usize, reason: &str) -> Record {
    Record {
        index,
        event: Event::Failed {
            reason: reason.into(),
        },
    }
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
    app.doctor.update_steps(vec![Record {
        index: 0,
        event: Event::Started,
    }]);
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("Running Watchers") && !screen.contains("Running setup"));
    app.doctor.log =
        Some("Running setup watchers\nCompleted setup watchers\nUpdates finished.\n".into());
    app.doctor.update_steps(vec![Record {
        index: 0,
        event: Event::Completed,
    }]);
    let screen = picture(&mut app, 94, 28);
    assert!(screen.contains("Done. 1 problem fixed.") && !screen.contains("Updates finished."));
}

#[test]
fn long_tool_output_preserves_earlier_and_later_results() {
    let (mut app, _home) = fixture();
    app.doctor.enter(Mode::Result);
    for name in ["first", "second", "third"] {
        let args = vec![format!("/{name}"), "update".into()];
        app.doctor
            .report
            .push(result::Step::command(name, &args, "Update"));
    }
    let log = format!(
        "Running /first update\nCompleted /first update\nRunning /second update\n{}\n/second update failed: exit 3\nRunning /third update\nCompleted /third update\n",
        "x".repeat(45000)
    );
    app.doctor.log = Some(log[log.len() - 32768..].into());
    app.doctor.update_steps(vec![
        Record {
            index: 0,
            event: Event::Completed,
        },
        failed(1, "exit 3"),
        Record {
            index: 2,
            event: Event::Completed,
        },
    ]);
    app.doctor.fail_pending("No result reported.");
    let screen = picture(&mut app, 94, 28);
    assert!(
        screen.contains("2 fixed, 1 failed.") && screen.contains("exit 3"),
        "{screen}"
    );
}

fn pruned(counts: &[usize]) -> Vec<Record> {
    counts
        .iter()
        .enumerate()
        .flat_map(|(index, &count)| {
            [
                Record {
                    index,
                    event: Event::Pruned { count },
                },
                Record {
                    index,
                    event: Event::Completed,
                },
            ]
        })
        .collect()
}

#[test]
fn missing_result_only_affects_its_step() {
    let (mut app, _home) = fixture();
    app.doctor.enter(Mode::Result);
    let args = vec!["setup".into(), "watchers".into()];
    app.doctor
        .report
        .push(result::Step::saved("Models".into(), Ok("Saved".into())));
    for name in ["first", "second", "third"] {
        app.doctor
            .report
            .push(result::Step::command(name, &args, "Restart"));
    }
    app.doctor.log = Some("Running setup watchers\nCompleted setup watchers\n".into());
    app.doctor.update_steps(vec![
        Record {
            index: 2,
            event: Event::Completed,
        },
        Record {
            index: 0,
            event: Event::Completed,
        },
    ]);
    app.doctor.fail_pending("No result reported.");
    let screen = picture(&mut app, 94, 28);
    assert!(
        screen.contains("3 fixed, 1 failed.") && screen.contains("✗ second"),
        "{screen}"
    );
    assert_eq!(screen.matches("No result reported.").count(), 1);
}

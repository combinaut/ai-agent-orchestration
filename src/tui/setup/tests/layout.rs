use super::*;

#[test]
fn setup_screens_leave_the_top_row_blank() {
    let mut app = wizard();
    let stages = [
        Stage::Ask(0),
        Stage::Ask(1),
        Stage::Plan,
        Stage::Install,
        Stage::Done,
    ];
    for stage in stages {
        app.visit(stage);
        assert_top_row(&mut app, 50, false);
        assert_top_row(&mut app, 80, true);
    }
}

fn assert_top_row(app: &mut App, width: u16, show_logo: bool) {
    let frame = picture_at(app, width, 24);
    assert!(frame.starts_with('\n'), "{frame}");
    assert_eq!(
        frame.lines().nth(1).unwrap().starts_with("  ▄▀█"),
        show_logo,
        "{frame}"
    );
}

#[test]
fn done_fits_at_eighty_columns_and_twenty_four_rows() {
    let mut app = wizard();
    app.logins = rows::missing_logins(&app.form, |id| id == "claude", false);
    app.finish = rows::done_rows(&sample_done_checks(false), &app.logins, true);
    app.visit(Stage::Done);
    let frame = picture_at(&mut app, 80, 24);
    for line in [
        "You're ready to go",
        "✔ Herdr reloaded · sidebar on",
        "☐ GitHub: not signed in yet, the PR watchers need it. Enter signs you in",
        "☐ Codex: not signed in yet. Enter signs you in",
        "Sidebar icons show after your next terminal restart.",
        "Change settings any time: orch setup",
        "  Enter start · Esc quit",
    ] {
        assert!(frame.contains(line), "missing {line:?}\n{frame}");
    }
}

#[test]
fn refused_plan_displays_its_reasons() {
    let reasons = ["Herdr needs an update", "The destination is already owned"];
    let actions = reasons.map(|reason| Action::Refuse(reason.into()));
    let mut app = App::new(wizard().form, &actions, 0);
    app.visit(Stage::Plan);
    let frame = picture_at(&mut app, 80, 24);
    assert!(frame.contains("Plan: 2 refusals"), "{frame}");
    for reason in reasons {
        assert!(frame.contains(reason), "{frame}");
    }
}

#[test]
fn active_question_has_a_marker_and_adjacent_help() {
    let mut app = wizard();
    app.visit(Stage::Ask(2));
    let frame = picture_at(&mut app, 84, 26);
    assert!(
        frame
            .contains("? Architect model\n    The model architects run on. ↑↓ moves, Enter picks."),
        "{frame}"
    );
}

#[test]
fn every_prompt_has_help_before_any_options() {
    let mut app = wizard();
    app.form.enabled.fill(true);
    for i in 0..app.questions().len() {
        app.visit(Stage::Ask(i));
        let frame = picture_at(&mut app, 100, 36);
        let mut lines = frame
            .lines()
            .skip_while(|l| !l.trim_start().starts_with("? "));
        assert!(
            lines
                .nth(1)
                .is_some_and(|s| s.starts_with("    ") && !s.contains('[')),
            "{frame}"
        );
    }
}

#[test]
fn plan_has_one_blank_line_before_keys() {
    let mut app = wizard();
    app.visit(Stage::Plan);
    for height in [18, 26, 36] {
        let frame = picture_at(&mut app, 84, height);
        assert!(
            frame.contains(&format!("{}\n\n  Enter  install", app.summary)),
            "{frame}"
        );
    }
}

#[test]
fn escape_confirms_stop_at_each_stage() {
    for (stage, attempted) in [
        (Stage::Ask(0), false),
        (Stage::Plan, false),
        (Stage::Plan, true),
    ] {
        let mut app = wizard();
        app.ready = true;
        if attempted {
            app.visit(Stage::Plan);
            keys(&mut app, &[Key::Enter]);
        }
        app.visit(stage);
        keys(&mut app, &[Key::Char('q'), Key::Char('Q'), Key::Esc]);
        let message = if attempted && stage != Stage::Install {
            "Files already installed stay in place."
        } else {
            "Nothing will be changed."
        };
        assert!(picture_at(&mut app, 80, 24).contains(message));
        keys(&mut app, &[Key::Esc]);
        assert!(app.confirm == Confirmation::None && app.stage == stage);
        keys(&mut app, &[Key::Esc, Key::Enter]);
        assert!(app.stage == Stage::Exit);
        assert_eq!(app.outcome, startup::Outcome::Stopped);
    }
}

#[test]
fn escape_stops_install_at_checkpoint() {
    let mut app = wizard();
    app.ready = true;
    app.visit(Stage::Install);
    keys(&mut app, &[Key::Esc]);
    assert!(app.stage == Stage::Exit);
    assert_eq!(app.outcome, startup::Outcome::Stopped);
}

#[test]
fn missing_logins_and_done_snapshots() {
    use crate::external::doctor::DoneCheck;
    let mut app = wizard();
    app.form.enabled[2] = true;
    app.form.detected.found[2] = true;
    let logins = rows::missing_logins(&app.form, |id| id == "codex", false);
    let labels: Vec<_> = logins.iter().map(|l| l.label).collect();
    assert_eq!(labels, ["Claude", "Gemini", "GitHub"]);

    app.logins = vec![];
    app.finish = rows::done_rows(&sample_done_checks(true), &app.logins, false);
    app.visit(Stage::Done);
    insta::assert_snapshot!("DoneAllSignedIn", picture_at(&mut app, 84, 26));

    app.logins = logins;
    app.finish = rows::done_rows(&sample_done_checks(false), &app.logins, true);
    insta::assert_snapshot!("DoneWithFont", picture_at(&mut app, 84, 26));

    let mut failed = sample_done_checks(true);
    failed[1] = DoneCheck::bad(
        "Herdr sidebar plugin is not active",
        "Run `herdr server reload-config` or restart Herdr.",
    );
    app.logins = vec![];
    app.finish = rows::done_rows(&failed, &app.logins, false);
    insta::assert_snapshot!("DoneFailedCheck", picture_at(&mut app, 84, 26));

    let mut clean = App::new(wizard().form, &[], 64);
    clean.visit(Stage::Plan);
    insta::assert_snapshot!("PlanNothingToInstall", picture_at(&mut clean, 84, 26));
}

#[test]
fn empty_text_line_restores_initial_and_hides_ctrl_u() {
    let mut app = wizard();
    app.visit(Stage::Ask(1));
    picture_at(&mut app, 84, 26);
    keys(&mut app, &[Key::Down; 5]);
    keys(&mut app, &[Key::Enter]);
    assert_eq!(app.keys(), "Type to edit      Enter  next      Esc  quit");

    let author_stage = Stage::Ask(app.questions().len() - app.form.fields.len());
    app.visit(author_stage);
    assert_eq!(app.keys(), "Type to edit      Enter  next      Esc  quit");
    app.event(&Event::Key(KeyEvent::new(
        Key::Char('u'),
        KeyModifiers::CONTROL,
    )));
    assert_eq!(app.form.fields[0].text, "");
    keys(&mut app, &[Key::Enter]);
    assert_eq!(app.form.fields[0].text, "sleistner");
    assert!(app.stage != author_stage);
}

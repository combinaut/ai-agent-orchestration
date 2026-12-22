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
        assert_top_row(&mut app, 80, stage != Stage::Done);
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
fn escape_quits_after_undo() {
    let mut app = wizard();
    app.visit(Stage::Done);
    app.undo = Some(true);
    app.ready = true;
    keys(&mut app, &[Key::Esc, Key::Enter]);
    assert!(app.stage == Stage::Exit);
    assert!(!app.start);
}

#[test]
fn done_fits_at_eighty_columns_and_twenty_four_rows() {
    let mut app = wizard();
    app.finish.extend(rows::finish(
        true,
        true,
        vec![
            ("PATH", "add ~/.local/bin"),
            ("Watchers", "check orch status"),
        ],
    ));
    app.finish.extend([
        "Install note: settings backed up".into(),
        "Chrome: Developer mode on → Load unpacked → ⌘⇧G → paste → Open".into(),
    ]);
    app.visit(Stage::Done);
    let frame = picture_at(&mut app, 80, 24);
    for line in [
        "✓ Installed",
        "✔ Claude Code signed in",
        "codex login",
        "/coordinate",
        "4. Watchers",
        "Change settings later",
        "Install note:",
        "Chrome: Developer mode on",
        "Enter  start now      Esc  quit",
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
    assert!(frame.contains("? Architect model  [ claude-opus-5-5 ]\n    The model architects run on. Enter keeps it, or type another."), "{frame}");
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
            frame.contains(&format!("{}\n\nEnter  install", app.summary)),
            "{frame}"
        );
    }
}

#[test]
fn undo_appears_only_in_the_plan_footer_when_available() {
    let mut app = wizard();
    app.visit(Stage::Plan);
    let first = picture_at(&mut app, 80, 24);
    assert!(!first.contains("undo setup"), "{first}");
    app.undo = Some(false);
    let repeat = picture_at(&mut app, 80, 24);
    assert!(
        repeat.contains("\nEnter  install      u  undo setup      Esc  quit"),
        "{repeat}"
    );
    assert_eq!(repeat.matches("undo setup").count(), 1, "{repeat}");
}

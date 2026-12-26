use super::*;

const SAVED: &str = "pr.author='current-author'\n\
    providers.enabled=['claude','codex','gemini']\n\
    models.coordinator='claude-opus-5-5'\n\
    models.architect='current-architect'\n\
    models.codex_worker='gpt-5.6-terra'\n\
    models.codex_smart='gpt-6.1-sol'\n\
    models.gemini_worker='gemini-4-neon-medium'\n\
    models.gemini_smart='gemini-4-neon-high'\n\
    herdr.bin='/saved/herdr'\n\
    herdr.socket='/saved/socket'\n";

#[test]
fn first_run_stops_for_every_detected_answer() {
    let mut app = wizard();
    assert_eq!(app.value(Question::Setting(0)), "sleistner");
    for role in 0..2 {
        assert_eq!(app.value(Question::Model(0, role)), "claude-opus-5-6");
        let choices = app.model_choices(0, role);
        assert_eq!(choices[0].value.as_deref(), Some("claude-opus-5-6"));
        assert!(choices[0].label.ends_with("current · default"));
        assert!(
            choices
                .iter()
                .any(|choice| choice.label == "claude-opus-5-5")
        );
    }
    accept_each_answer(&mut app, false);
}

#[test]
fn model_note_fits_at_44_columns_and_click_picks_choice() {
    let mut app = wizard();
    app.visit(Stage::Ask(1));
    assert!(matches!(app.active(), Some(Question::Model(0, 0))));
    let frame = picture_at(&mut app, 44, 24);
    assert!(frame.contains("current · default"), "{frame}");
    let hit = app.hits[1].0;
    app.event(&crossterm::event::Event::Mouse(
        crossterm::event::MouseEvent {
            kind: crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            column: hit.x + 1,
            row: hit.y,
            modifiers: crossterm::event::KeyModifiers::NONE,
        },
    ));
    assert_eq!(app.selected(), 1);
    keys(&mut app, &[Key::Enter]);
    assert_eq!(app.value(Question::Model(0, 0)), "claude-fable-5-2");
    assert!(matches!(app.active(), Some(Question::Model(0, 1))));
}

#[test]
fn rerun_stops_for_every_saved_answer() {
    let mut app = configured_wizard(SAVED, false);
    app.form.detected.found[2] = true;
    assert_eq!(app.value(Question::Setting(0)), "current-author");
    assert_eq!(app.value(Question::Model(0, 0)), "claude-opus-5-5");
    accept_each_answer(&mut app, true);
    assert_eq!(app.form.render().unwrap(), SAVED);
}

#[test]
fn missing_tools_keep_their_selection_without_model_questions() {
    let mut app = wizard();
    app.ready = true;
    keys(&mut app, &[Key::Down; 2]);
    keys(
        &mut app,
        &[Key::Char(' '), Key::Down, Key::Down, Key::Char(' ')],
    );
    assert!(app.form.enabled[2] && app.form.enabled[4]);
    accept_each_answer(&mut app, false);
}

fn accept_each_answer(app: &mut App, gemini: bool) {
    let mut questions = vec![
        Question::Tools,
        Question::Model(0, 0),
        Question::Model(0, 1),
        Question::Model(1, 0),
        Question::Model(1, 1),
    ];
    if gemini {
        questions.extend([Question::Model(2, 0), Question::Model(2, 1)]);
    }
    questions.extend([
        Question::Setting(0),
        Question::Setting(1),
        Question::Setting(2),
    ]);
    let config = app.form.render().unwrap();
    for (i, question) in questions.into_iter().enumerate() {
        assert!(app.stage == Stage::Ask(i));
        assert!(app.active() == Some(question));
        assert_prompt(app, question);
        keys(app, &[Key::Enter]);
        if i > 0 {
            let answered = format!("✔ {}: {}", app.label(question), app.value(question));
            let frame = picture_at(app, 110, 36);
            assert!(frame.contains(&answered), "{frame}");
        }
    }
    assert!(app.stage == Stage::Plan);
    assert_eq!(app.form.render().unwrap(), config);
}

fn assert_prompt(app: &mut App, question: Question) {
    let frame = picture_at(app, 110, 36);
    let prompt = match question {
        Question::Tools => "? Which AI tools should the kit use?".into(),
        Question::Model(..) => format!("? {}", app.label(question)),
        Question::Setting(_) => format!("? {}  [ {} ]", app.label(question), app.value(question)),
    };
    assert!(
        frame.contains(&format!("{prompt}\n    {}", app.help(question))),
        "{frame}"
    );
}

#[test]
fn only_other_allows_skipping_an_empty_answer() {
    let mut app = wizard();
    app.form.enabled[4] = true;
    app.form.detected.found[4] = true;
    app.visit(Stage::Ask(5));
    app.ready = true;
    keys(&mut app, &[Key::Enter]);
    assert!(picture_at(&mut app, 84, 26).contains("Enter empty to skip"));
    keys(&mut app, &[Key::Enter]);
    assert!(app.active() == Some(Question::Model(4, 1)));
}

#[test]
fn control_c_stops_before_completion() {
    for stage in [Stage::Ask(0), Stage::Plan, Stage::Install] {
        let mut app = wizard();
        app.visit(stage);
        app.ready = true;
        app.event(&Event::Key(KeyEvent::new(
            Key::Char('c'),
            KeyModifiers::CONTROL,
        )));
        assert!(app.stage == Stage::Exit);
        assert_eq!(app.outcome, startup::Outcome::Stopped);
    }
}

#[test]
fn escape_closes_done() {
    let mut app = wizard();
    app.visit(Stage::Done);

    app.ready = true;
    keys(&mut app, &[Key::Esc, Key::Enter]);
    assert!(app.stage == Stage::Exit);
    assert_eq!(app.outcome, startup::Outcome::Finished);
    app.visit(Stage::Done);
    keys(&mut app, &[Key::Enter]);
    assert_eq!(app.outcome, startup::Outcome::Start);
}

#[test]
fn invalid_answers_keep_the_current_question() {
    let mut app = wizard();
    app.ready = true;
    let first = app.questions().len() - app.form.fields.len();
    for (i, value) in ["claude-opus-5-6[1m]", "/nope/herdr"]
        .into_iter()
        .enumerate()
    {
        app.visit(Stage::Ask(first + i));
        keys(&mut app, &value.chars().map(Key::Char).collect::<Vec<_>>());
        keys(&mut app, &[Key::Enter]);
        assert!(app.stage == Stage::Ask(first + i));
        assert_ne!(app.error, "");
        keys(&mut app, &[Key::Char('a')]);
        assert_eq!(app.error, "");
    }
}

#[test]
fn ctrl_c_finishes_verification() {
    for stage in [Stage::Verify, Stage::Done] {
        let mut app = wizard();
        app.visit(stage);
        app.ready = true;
        app.event(&Event::Key(KeyEvent::new(
            Key::Char('c'),
            KeyModifiers::CONTROL,
        )));
        assert!(app.stage == Stage::Exit);
        assert_eq!(app.outcome, startup::Outcome::Finished);
    }
}

use super::*;

const SAVED: &str = "pr.author='current-author'\n\
    providers.enabled=['claude','codex']\n\
    models.coordinator='current-coordinator'\n\
    models.architect='current-architect'\n\
    models.codex_worker='current-worker'\n\
    models.codex_smart='current-smart'\n\
    herdr.bin='/saved/herdr'\n\
    herdr.socket='/saved/socket'\n";

#[test]
fn first_run_stops_for_every_detected_answer() {
    let mut app = wizard();
    assert_eq!(app.value(Question::Setting(0)), "sleistner");
    accept_each_answer(&mut app);
}

#[test]
fn rerun_stops_for_every_saved_answer() {
    let mut app = configured_wizard(SAVED, false);
    assert_eq!(app.value(Question::Setting(0)), "current-author");
    accept_each_answer(&mut app);
    assert_eq!(app.form.render().unwrap(), SAVED);
}

fn accept_each_answer(app: &mut App) {
    let questions = [
        Question::Tools,
        Question::Model(0, 0),
        Question::Model(0, 1),
        Question::Model(1, 0),
        Question::Model(1, 1),
        Question::Setting(0),
        Question::Setting(1),
        Question::Setting(2),
    ];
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

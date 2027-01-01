use super::*;
use crate::providers::wizard::TOOLS;

fn select(app: &mut App, name: &str) {
    app.index = app
        .visible()
        .iter()
        .position(|row| row.setting.key == name)
        .unwrap();
}

#[test]
fn model_picker_shows_setup_choices_and_marks() {
    let (mut app, _home) = setup(Page::Models);
    select(&mut app, "models.coordinator");
    let current = TOOLS[0].known[0];
    std::fs::write(
        app.store.path(),
        format!("[models]\ncoordinator = {current:?}\n"),
    )
    .unwrap();
    app.event(&key(Key::Enter));
    let screen = picture(&mut app, 100, 26);
    for model in TOOLS[0].known {
        assert!(screen.contains(model), "{screen}");
    }
    for (model, mark) in [(current, "current"), (TOOLS[0].defaults[0], "default")] {
        assert!(
            screen
                .lines()
                .any(|line| line.contains(model)
                    && line.trim_end_matches(['│', ' ']).ends_with(mark)),
            "{screen}"
        );
    }
    assert!(screen.contains("Other…"), "{screen}");
    app.event(&key(Key::Esc));
    assert_eq!(app.changes(), 0);
}

#[test]
fn picking_a_model_stages_it_until_apply() {
    let (mut app, _home) = setup(Page::Models);
    super::writes::monitor(&app);
    select(&mut app, "models.coordinator");
    burst(
        &mut app,
        &[key(Key::Enter), key(Key::Down), key(Key::Enter)],
    );
    let model = TOOLS[0].known[0];
    assert_eq!(app.draft.edits["ORCH_COORDINATOR_MODEL"], model);
    assert!(!app.store.path().exists());
    assert!(picture(&mut app, 100, 26).contains("1 change not applied"));
    type_text(&mut app, "a");
    assert!(
        std::fs::read_to_string(app.store.path())
            .unwrap()
            .contains(model)
    );
    type_text(&mut app, "u");
    assert_eq!(
        app.draft.edits["ORCH_COORDINATOR_MODEL"],
        TOOLS[0].defaults[0]
    );
}

#[test]
fn other_accepts_a_custom_model() {
    let (mut app, _home) = setup(Page::Models);
    select(&mut app, "models.coordinator");
    app.event(&key(Key::Enter));
    for _ in 0..=TOOLS[0].known.len() {
        app.event(&key(Key::Down));
    }
    app.event(&key(Key::Enter));
    type_text(&mut app, "gpt nonsense ; rm");
    app.event(&key(Key::Enter));
    assert_eq!(app.changes(), 0);
    assert!(app.notice.contains("model ID"));
    app.event(&key(Key::Esc));
    app.event(&key(Key::Enter));
    for _ in 0..=TOOLS[0].known.len() {
        app.event(&key(Key::Down));
    }
    app.event(&key(Key::Enter));
    type_text(&mut app, "local/new-model");
    app.event(&key(Key::Enter));
    assert_eq!(app.draft.edits["ORCH_COORDINATOR_MODEL"], "local/new-model");
}

#[test]
fn effort_picker_shows_configurable_values() {
    let (mut app, _home) = setup(Page::Models);
    for (name, empty) in [
        ("models.coordinator_effort", true),
        ("models.codex_worker_reasoning_effort", false),
    ] {
        select(&mut app, name);
        app.event(&key(Key::Enter));
        let screen = picture(&mut app, 100, 26);
        let values: Vec<_> = screen
            .lines()
            .filter_map(|line| {
                line.split_once('│')?
                    .1
                    .trim_start_matches([' ', '▸'])
                    .split_whitespace()
                    .next()
            })
            .collect();
        assert!(
            crate::domain::settings::EFFORTS
                .iter()
                .all(|effort| values.contains(effort)),
            "{screen}"
        );
        assert_eq!(screen.contains("empty"), empty, "{screen}");
        app.event(&key(Key::Esc));
    }
}

#[test]
fn the_time_to_stay_signed_in_is_picked_from_a_list() {
    let (mut app, _home) = setup(Page::Advanced);
    select(&mut app, "remote.stay_signed_in");
    assert_eq!(app.current().unwrap().section, "Remote");
    app.event(&key(Key::Enter));
    let screen = picture(&mut app, 100, 40);
    for choice in crate::domain::settings::STAYS {
        assert!(screen.contains(choice), "{screen}");
    }
    assert!(!screen.contains("Other"), "{screen}");
}

#[test]
fn reset_uses_picker_defaults() {
    let (mut app, _home) = setup(Page::Models);
    let defaults = TOOLS
        .iter()
        .flat_map(|tool| tool.models.into_iter().zip(tool.defaults));
    for (name, default) in defaults.filter(|(_, default)| !default.is_empty()) {
        select(&mut app, name);
        let setting = app.current().unwrap().setting;
        type_text(&mut app, "u");
        assert_eq!(app.draft.value(setting), default, "{name}: {}", app.notice);
    }
}

#[test]
fn clicking_an_effort_stages_the_choice() {
    let (mut app, _home) = setup(Page::Models);
    select(&mut app, "models.coordinator_effort");
    app.event(&key(Key::Enter));
    let screen = picture(&mut app, 80, 24);
    let y = screen.lines().position(|s| s.contains("xhigh")).unwrap();
    let x = screen.lines().nth(y).unwrap().find("xhigh").unwrap();
    app.event(&click(
        MouseButton::Left,
        x.try_into().unwrap(),
        y.try_into().unwrap(),
    ));
    assert_eq!(app.draft.edits["ORCH_COORDINATOR_EFFORT"], "xhigh");
}

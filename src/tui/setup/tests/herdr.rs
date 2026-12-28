use super::*;

#[test]
fn author_leads_to_the_plan_with_saved_herdr_settings() {
    let mut app = configured_wizard(
        "herdr.bin='/Users/test/.local/bin/herdr'\nherdr.socket='/mine.sock'",
        false,
    );
    app.visit(Stage::Ask(app.questions().len() - 1));
    app.ready = true;
    keys(&mut app, &[Key::Enter]);
    assert!(app.stage == Stage::Plan);
    let plan = picture_at(&mut app, 90, 36);
    assert!(plan.contains("Herdr executable: ~/.local/bin/herdr"));
    assert!(plan.contains("Herdr socket: /mine.sock"));
}

#[test]
fn gone_herdr_path_is_replaced_in_plan_and_settings() {
    let mut app = configured_wizard("herdr.bin='/gone/herdr'", false);
    app.visit(Stage::Plan);
    let plan = picture_at(&mut app, 90, 36);
    assert!(
        plan.contains("Herdr executable: ~/.local/bin/herdr"),
        "{plan}"
    );
    let settings: toml::Table = app.form.render().unwrap().parse().unwrap();
    assert_eq!(
        settings["herdr"]["bin"].as_str(),
        Some("/Users/test/.local/bin/herdr")
    );
}

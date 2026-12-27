use super::*;

#[test]
fn author_leads_to_the_plan_with_saved_herdr_settings() {
    let mut app = configured_wizard("herdr.bin='/mine'\nherdr.socket='/mine.sock'", false);
    app.visit(Stage::Ask(app.questions().len() - 1));
    app.ready = true;
    keys(&mut app, &[Key::Enter]);
    assert!(app.stage == Stage::Plan);
    let plan = picture_at(&mut app, 90, 36);
    assert!(plan.contains("Herdr executable: /mine"));
    assert!(plan.contains("Herdr socket: /mine.sock"));
}

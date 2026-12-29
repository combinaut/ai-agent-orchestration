use super::*;

#[test]
fn architect_name_preview_cancel_and_save() {
    let (mut app, _home) = popup();
    for _ in 0..3 {
        app.event(&key(Key::Down));
    }
    insta::assert_snapshot!("architect_name", picture(&mut app, 94, 18));
    app.event(&key(Key::Enter));
    clear(&mut app);
    type_text(&mut app, ">>{name}");
    insta::assert_snapshot!("name_preview", picture(&mut app, 94, 18));
    app.event(&key(Key::Esc));
    assert!(!app.store.path().exists());
    app.event(&key(Key::Enter));
    clear(&mut app);
    type_text(&mut app, "fixed");
    app.event(&key(Key::Enter));
    insta::assert_snapshot!("name_refused", picture(&mut app, 94, 18));
    assert!(!app.store.path().exists());
    clear(&mut app);
    type_text(&mut app, ">>{name}");
    app.event(&key(Key::Enter));
    assert!(
        std::fs::read_to_string(app.store.path())
            .unwrap()
            .contains(">>{name}")
    );
    edit_separator(&mut app);
}

fn edit_separator(app: &mut App) {
    burst(app, &[key(Key::Down), key(Key::Enter)]);
    clear(app);
    type_text(app, "/");
    assert!(picture(app, 94, 18).contains(">>Custom/Tools"));
    app.event(&key(Key::Enter));
    assert!(
        std::fs::read_to_string(app.store.path())
            .unwrap()
            .contains("name_separator = \"/\"")
    );
}

fn clear(app: &mut App) {
    app.event(&Event::Key(KeyEvent::new(
        Key::Char('u'),
        KeyModifiers::CONTROL,
    )));
}

#[test]
fn failed_name_save_keeps_typed_value() {
    let (mut app, _home) = popup();
    for _ in 0..3 {
        app.event(&key(Key::Down));
    }
    let setting = app.visible()[0].setting;
    app.draft.stage(setting, ">>{name}").unwrap();
    std::fs::create_dir(app.store.path()).unwrap();
    let row = app.visible()[0];
    assert!(app.save_name(row).is_err());
    assert_eq!(app.draft.value(setting), ">>{name}");
}

#[test]
fn saving_name_keeps_other_edits_pending() {
    let (mut app, _home) = popup();
    let setting = crate::domain::settings::settings()
        .find(|setting| setting.key == "doctor.timeout_s")
        .unwrap();
    app.draft.stage(setting, "73").unwrap();
    for _ in 0..3 {
        app.event(&key(Key::Down));
    }
    app.event(&key(Key::Enter));
    clear(&mut app);
    type_text(&mut app, ">>{name}");
    app.event(&key(Key::Enter));
    assert_eq!(app.draft.value(setting), "73");
    assert!(
        !std::fs::read_to_string(app.store.path())
            .unwrap()
            .contains("73")
    );
}

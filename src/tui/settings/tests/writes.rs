use super::*;
use std::fs;

pub(super) fn monitor(app: &App) -> std::path::PathBuf {
    let dir = app
        .store
        .path()
        .with_file_name("coordinator")
        .join("watchers");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("coordinator-feed.monitor"),
        format!("1 0 0 0 {}\n", std::process::id()),
    )
    .unwrap();
    dir.join("coordinator-feed.log")
}

#[test]
fn apply_changes_only_value_bytes_and_sends_once() {
    let (mut app, _home) = setup(Page::Panels);
    let original = "# keep\r\n[herdr]\r\ntodo_popup  =  true  # yes\r\n\r\n[pr]\r\nauthor='abc'";
    fs::write(app.store.path(), original).unwrap();
    let feed = monitor(&app);
    type_text(&mut app, " ");
    app.event(&key(Key::Esc));
    type_text(&mut app, "aa");
    assert!(app.finished(), "{}", app.notice);
    assert_eq!(
        fs::read_to_string(app.store.path()).unwrap(),
        original.replace("true", "false")
    );
    let line = fs::read_to_string(feed).unwrap();
    assert!(line.ends_with(" settings: SETTINGS APPLY herdr.todo_popup (start)\n"));
    assert_eq!(line.lines().count(), 1);
}

#[test]
fn conflict_blocks_entire_batch_and_close() {
    let (mut app, _home) = setup(Page::Panels);
    let feed = monitor(&app);
    type_text(&mut app, " ");
    app.event(&key(Key::Down));
    type_text(&mut app, " ");
    app.event(&key(Key::Esc));
    let conflict = "[herdr]\ntodo_popup=false\n";
    fs::write(app.store.path(), conflict).unwrap();
    type_text(&mut app, "a ");
    assert!(matches!(app.focus, Focus::Close));
    assert_eq!(app.draft.edits.len(), 2);
    assert_eq!(fs::read_to_string(app.store.path()).unwrap(), conflict);
    assert!(!feed.exists());
    type_text(&mut app, "s");
    assert!(app.finished());
}

#[test]
fn missing_monitor_blocks_write_and_failed_notification_is_retryable() {
    let (mut app, _home) = setup(Page::Panels);
    type_text(&mut app, " a");
    assert!(!app.store.path().exists());
    assert!(app.notice.contains("not saved") && app.notice.contains("Start the Coordinator"));
    let feed = monitor(&app);
    fs::create_dir(&feed).unwrap();
    type_text(&mut app, "a");
    assert!(app.store.path().exists(), "{}", app.notice);
    assert_eq!(app.draft.pending, ["herdr.todo_popup"]);
    fs::remove_dir(&feed).unwrap();
    fs::write(app.store.path(), "# external change").unwrap();
    type_text(&mut app, "a");
    assert!(feed.exists());
    assert_eq!(
        fs::read_to_string(app.store.path()).unwrap(),
        "# external change"
    );
}

#[test]
fn invalid_number_and_environment_override_cannot_stage() {
    let (mut app, _home) = setup(Page::Advanced);
    app.event(&key(Key::Enter));
    type_text(&mut app, "x");
    app.event(&key(Key::Enter));
    assert!(matches!(app.focus, Focus::Edit(..)));
    app.event(&key(Key::Esc));
    app.draft.env.insert("ORCH_ASK_TIMEOUT_S", "42".into());
    app.event(&key(Key::Enter));
    assert!(app.notice.contains("wins"));
    assert!(app.draft.edits.is_empty());
}

#[test]
fn search_opens_status_without_toggling() {
    let (mut app, _home) = setup(Page::Advanced);
    type_text(&mut app, "/statusline");
    burst(
        &mut app,
        &[
            key(Key::Enter),
            key(Key::Enter),
            key(Key::Down),
            key(Key::Enter),
        ],
    );
    assert!(app.status_open());
    assert_eq!(app.index, 1);
    assert!(app.draft.edits.is_empty());
}

#[test]
fn repeating_enter_cannot_override_a_concurrent_edit() {
    let (mut app, _home) = setup(Page::SourceControl);
    app.event(&key(Key::Enter));
    type_text(&mut app, "mine");
    fs::write(app.store.path(), "[pr]\nauthor='another'").unwrap();
    burst(&mut app, &[key(Key::Enter), key(Key::Enter)]);
    assert!(matches!(app.focus, Focus::Edit(..)));
    assert!(app.draft.edits.is_empty());
}

#[test]
fn applying_preserves_dotted_and_inline_settings() {
    for text in [
        "herdr = { todo_popup = true } # keep",
        "herdr.todo_popup = true\n",
        "[herdr] # keep\ntodo_popup = true",
    ] {
        let (mut app, _home) = setup(Page::Panels);
        fs::write(app.store.path(), text).unwrap();
        monitor(&app);
        type_text(&mut app, " a");
        assert_eq!(
            fs::read_to_string(app.store.path()).unwrap(),
            text.replace("true", "false")
        );
    }
}

#[test]
fn no_writes_for_missing_override_or_invalid_toml() {
    let (mut app, _home) = fixture(Page::Panels, false);
    monitor(&app);
    type_text(&mut app, " a");
    assert!(!app.store.path().exists());
    fs::write(app.store.path(), "[pr").unwrap();
    type_text(&mut app, " a");
    assert_eq!(fs::read_to_string(app.store.path()).unwrap(), "[pr");
}

#[test]
fn status_conflict_can_be_reverted_and_edited() {
    let (mut app, _home) = status_setup();
    type_text(&mut app, " ");
    fs::write(app.store.path(), "statusline.blocks = [\"repo\"]").unwrap();
    type_text(&mut app, "a");
    assert!(app.notice.contains("changed"));
    assert!(app.footer(usize::MAX).contains("r revert"));
    type_text(&mut app, "r");
    assert!(app.draft.edits.is_empty());
    assert_eq!(app.preview().to_string(), "my-repo");
    type_text(&mut app, " a");
    assert_eq!(
        fs::read_to_string(app.store.path()).unwrap(),
        "statusline.blocks = []"
    );
}

#[test]
fn missing_key_in_inline_table_keeps_existing_entries() {
    for text in [
        "herdr = {}",
        "herdr = { todo_popup = true, }",
        "herdr = { todo_popup = true }",
    ] {
        let (mut app, _home) = setup(Page::Panels);
        fs::write(app.store.path(), text).unwrap();
        monitor(&app);
        app.event(&key(Key::Down));
        type_text(&mut app, " a");
        assert!(app.draft.edits.is_empty(), "{}", app.notice);
        let saved = fs::read_to_string(app.store.path()).unwrap();
        assert!(saved.contains("todo_pane = "), "{saved}");
    }
}

#[test]
fn clicking_wrapped_value_opens_editor() {
    let (mut app, _home) = setup(Page::SourceControl);
    let author = app.visible()[0].setting;
    app.draft.stage(author, "long-author-login-value").unwrap();
    picture(&mut app, 44, 24);
    let first = row_hit(&app, 0);
    assert!(first.height >= 2, "{first:?}");
    app.event(&click(MouseButton::Left, first.x + 5, first.y));
    assert!(matches!(app.focus, Focus::Browse));
    app.event(&click(MouseButton::Left, first.x + 5, first.y + 1));
    assert!(matches!(app.focus, Focus::Edit(..)));
}

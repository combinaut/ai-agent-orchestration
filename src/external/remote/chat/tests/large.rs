use super::*;

#[test]
fn words_before_and_after_large_claude_records_are_reachable() {
    for size in [200 * 1024, 5 * 1024 * 1024] {
        check_size(size);
    }
}
fn check_size(size: usize) {
    let home = tempfile::tempdir().unwrap();
    let source = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sid.jsonl");
    fs::write(
        &file,
        line("before") + &line(&"x".repeat(size)) + &line("after"),
    )
    .unwrap();
    let latest = source.read(None, None).unwrap();
    assert_eq!(latest.page.items.last().unwrap().text, "after");
    let mut items = latest.page.items;
    let mut cursor = latest.page.before;
    for _ in 0..2 {
        let Some(before) = cursor else { break };
        let mut page = source.read(Some(&before), None).unwrap().page;
        page.items.append(&mut items);
        items = page.items;
        cursor = page.before;
    }
    assert_eq!(items.first().unwrap().text, "before");
    assert_eq!(items.len(), 3);
    assert_eq!(items[1].kind, ChatKind::Gap);
}

#[test]
fn the_next_tick_delivers_the_appended_word_with_its_own_id() {
    use std::io::Write;
    let home = tempfile::tempdir().unwrap();
    let source = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sid.jsonl");
    let mut file = fs::File::create(path).unwrap();
    file.write_all(line("start").as_bytes()).unwrap();
    let mut stamp = source.read(None, None).unwrap().stamp;
    for size in [200 * 1024, 5 * 1024 * 1024] {
        let row = json!({"sessionId":"sid","type":"user","message":{"content":[{"type":"tool_result","content":"x".repeat(size)}]}});
        writeln!(file, "{row}").unwrap();
        let gap = source.read(None, stamp).unwrap();
        assert_eq!(gap.page.items[0].kind, ChatKind::Gap);
        file.write_all(line("continued").as_bytes()).unwrap();
        let next = source.read(None, gap.stamp).unwrap();
        stamp = next.stamp;
        let word = next.page.items.last().unwrap();
        assert_eq!(word.text, "continued");
        assert_ne!(gap.page.items[0].id, word.id);
    }
}

#[test]
fn unfinished_large_tail_keeps_history_accessible() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("sid.jsonl"), line("start") + &"x".repeat(80000)).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert_eq!(page.items, []);
    let cursor = page.before.unwrap();
    assert_eq!(
        src.read(Some(&cursor), None).unwrap().page.items[0].text,
        "start"
    );
}

#[test]
fn a_shorter_log_starts_a_new_generation() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sid.jsonl");
    fs::write(&path, line("start").repeat(200)).unwrap();
    let first = src.read(None, None).unwrap();
    fs::write(&path, line("reset").repeat(180)).unwrap();
    let next = src.read(None, first.stamp).unwrap();
    assert_ne!(first.page.generation, next.page.generation);
    assert!(src.read(first.page.before.as_deref(), next.stamp).is_none());
    assert!(src.read(next.page.before.as_deref(), next.stamp).is_some());
}

#[test]
fn a_first_picture_has_no_earlier_cursor() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let image = json!({"type":"image","source":{"data":"A".repeat(200_000)}});
    let row = json!({"sessionId":"sid","type":"user","message":{"content":[image]}});
    fs::write(dir.join("sid.jsonl"), format!("{row}\n")).unwrap();
    let page = src.read(None, None).unwrap().page;
    assert!(page.before.is_none());
    assert_eq!(
        serde_json::to_value(&page.items[0]).unwrap()["attachment"],
        "Picture"
    );
}

#[test]
fn large_attachment_metadata_is_silent() {
    let home = tempfile::tempdir().unwrap();
    let src = source(home.path(), Runtime::Claude);
    let dir = home.path().join("projects/demo");
    fs::create_dir_all(&dir).unwrap();
    let row =
        json!({"sessionId":"sid","type":"attachment","attachment":{"content":"x".repeat(90000)}});
    fs::write(dir.join("sid.jsonl"), format!("{row}\n")).unwrap();
    assert_eq!(src.read(None, None).unwrap().page.items, []);
}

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
    let first = source.read(None, None).unwrap();
    for size in [200 * 1024, 5 * 1024 * 1024] {
        let row = json!({"sessionId":"sid","type":"user","message":{"content":[{"type":"tool_result","content":"x".repeat(size)}]}});
        writeln!(file, "{row}").unwrap();
        let gap = source.read(None, first.stamp).unwrap();
        assert_eq!(gap.page.items[0].kind, ChatKind::Gap);
        file.write_all(line("continued").as_bytes()).unwrap();
        let next = source.read(None, gap.stamp).unwrap();
        let word = next.page.items.last().unwrap();
        assert_eq!(word.text, "continued");
        assert_ne!(gap.page.items[0].id, word.id);
    }
}

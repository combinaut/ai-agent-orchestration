use super::*;
use crate::external::statusline::Preview;
use std::fs;

fn preview_values(dir: &std::path::Path, repo: &str, color: bool, icons: bool) -> Preview {
    let root = dir.join(".claude");
    let cache = fs::read(root.join("coordinator/usage-cache.json")).unwrap();
    let cache = serde_json::from_slice(&cache).unwrap();
    let usage = crate::domain::usage::line(&crate::Provider::ALL, &cache, 1_000_000., color, icons);
    Preview::from_files(&dir.join(repo), &root, Some(usage))
}

fn fixture() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::create_dir_all(dir.join("shop/.git/worktrees/demo")).unwrap();
    fs::write(dir.join("shop/.git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::create_dir(dir.join("demo")).unwrap();
    fs::write(
        dir.join("demo/.git"),
        "gitdir: ../shop/.git/worktrees/demo\n",
    )
    .unwrap();
    fs::write(dir.join("shop/.git/worktrees/demo/commondir"), "../..\n").unwrap();
    fs::write(
        dir.join("shop/.git/worktrees/demo/HEAD"),
        "ref: refs/heads/feat/demo\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join(".claude/coordinator")).unwrap();
    fs::write(
        dir.join(".claude/settings.json"),
        r#"{"outputStyle":"terse"}"#,
    )
    .unwrap();
    fs::write(dir.join(".claude/coordinator/usage-cache.json"),
        r#"{"limits":{"claude":[{"label":"Weekly","used":30,"reset":1302400,"duration":604800,"observed":1000000,"bucket_id":null,"quota_group":null}]}}"#).unwrap();
    root
}

#[test]
fn live_values_and_block_colours() {
    let (mut app, _home) = status_setup();
    let root = fixture();
    app.status_values = preview_values(root.path(), "shop", true, true);
    let preview = app.preview();
    assert_eq!(
        preview.to_string(),
        "Opus 5.6 | 81% 191k | shop |  main | terse | \u{102000} 30% · \u{10200f} ? · \u{10200e} ?"
    );
    let colours = preview.lines[0]
        .spans
        .iter()
        .filter(|s| !s.content.trim().is_empty())
        .map(|s| format!("{} {:?}", s.content, s.style.fg))
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!("block_colours", colours);
    let screen = picture(&mut app, 94, 28);
    let mut page = screen
        .lines()
        .filter_map(|line| line.split_once('│').map(|(_, page)| page));
    page.find(|line| line.contains("AI usage")).unwrap();
    assert_eq!(page.next().unwrap().trim(), "");
    assert_eq!(page.next().unwrap().trim(), "Preview");
    assert!(page.next().unwrap().contains("Opus 5.6"));
    assert!(
        screen
            .lines()
            .skip_while(|line| !line.ends_with(" Preview"))
            .skip(1)
            .any(|line| line.contains("\u{10200e}")),
        "{screen}"
    );
    insta::assert_snapshot!("live_status", screen);
}

#[test]
fn preview_with_three_vendor_icons_fits_at_94_columns() {
    let (mut app, _home) = status_setup();
    app.blocks = status::order("model,context,repo,style,usage");
    app.status_values.repo.name = "1.2.1".into();
    app.status_values.style = "trial".into();
    app.status_values.usage = Some("\u{102000} 58% · \u{10200f} 28% · \u{10200e} 8%".into());

    let screen = picture(&mut app, 94, 28);
    let page: Vec<_> = screen
        .lines()
        .filter_map(|line| line.split_once('│').map(|(_, body)| body))
        .collect();
    let label = page.iter().position(|line| *line == " Preview").unwrap();
    assert_eq!(page[label - 1].trim(), "");
    assert_eq!(
        page[label + 1],
        " Opus 5.6 | 81% 191k | 1.2.1 | trial | \u{102000} 58% · \u{10200f} 28% · \u{10200e} 8%"
    );
}

#[test]
fn worktree_hides_branch_and_default_style_and_respects_order() {
    let (mut app, _home) = status_setup();
    let root = fixture();
    let dir = root.path();
    fs::write(
        dir.join(".claude/settings.json"),
        r#"{"outputStyle":"default"}"#,
    )
    .unwrap();
    app.status_values = preview_values(dir, "demo", false, false);
    assert_eq!(app.status_values.repo.branch, "feat/demo");
    assert_eq!(
        app.status_values.usage.as_deref(),
        Some("C 30% · X ? · G ?")
    );
    type_text(&mut app, "J");
    assert_eq!(
        app.preview().to_string(),
        "81% 191k | Opus 5.6 | shop |  demo | C 30% · X ? · G ?"
    );
    type_text(&mut app, " ");
    assert!(!app.preview().to_string().contains("Opus"));
    app.blocks = status::order("style,branch");
    assert_eq!(app.preview().to_string(), "(empty)");
}

#[test]
fn status_notice_uses_installed_interval() {
    for (interval, expected) in [
        ("{}", "after the next message"),
        (r#"{"refreshInterval":12}"#, "within 12s"),
    ] {
        let (mut app, home) = status_setup();
        let mut status: serde_json::Value = serde_json::from_str(interval).unwrap();
        status["command"] = serde_json::json!("orch statusline");
        fs::write(
            home.path().join("settings.json"),
            serde_json::json!({"statusLine":status}).to_string(),
        )
        .unwrap();
        type_text(&mut app, "Ja");
        assert!(app.notice.contains(expected), "{}", app.notice);
    }
}

#[test]
fn status_and_panel_edits_apply_from_models() {
    let (mut app, _home) = super::fixture(Page::Panels, false);
    fs::write(app.store.path(), "[pr]\nauthor='x'\n").unwrap();
    type_text(&mut app, " ");
    app.event(&key(Key::Left));
    burst(&mut app, &[key(Key::Up), key(Key::Tab)]);
    type_text(&mut app, "J");
    assert_eq!(
        fs::read_to_string(app.store.path()).unwrap(),
        "[pr]\nauthor='x'\n"
    );
    burst(&mut app, &[key(Key::Left), key(Key::Down), key(Key::Down)]);
    assert!(picture(&mut app, 100, 26).contains("2 changes not applied"));
    let feed = super::writes::monitor(&app);
    type_text(&mut app, "a");
    let text = fs::read_to_string(app.store.path()).unwrap();
    assert!(
        text.contains("blocks = [\"context\", \"model\""),
        "{}",
        app.notice
    );
    assert!(text.contains("todo_popup = false"));
    assert!(app.draft.edits.is_empty());
    assert!(
        !fs::read_to_string(feed)
            .unwrap()
            .contains("statusline.blocks")
    );
    assert!(
        !app.store
            .path()
            .with_file_name("coordinator")
            .join("usage/statusline-blocks")
            .exists()
    );
}

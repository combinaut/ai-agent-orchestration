use super::*;

#[test]
fn ignores_unknown_block_with_spaces() {
    let home = tempfile::tempdir().unwrap();
    let vars = [("ORCH_STATUSLINE_BLOCKS", "unknown model,model")];
    assert_eq!(
        render(home.path(), &prompt(), &vars),
        "\x1b[38;2;217;119;87mClaude\x1b[0m\n"
    );
}

#[test]
fn order_and_overrides() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let config = d.join(".claude/orchestration.toml");
    let cache = d.join(".orch/state/usage/statusline-blocks");
    let line = |vars: &[(&str, &str)]| render(d, &prompt(), vars);
    let default = line(&[]);
    assert_eq!(
        default,
        line(&[(
            "ORCH_STATUSLINE_BLOCKS",
            "model,context,repo,worktree,branch,style,usage"
        )])
    );
    fs::write(&config, "[statusline]\nblocks=['style','model']").unwrap();
    let reordered = line(&[]);
    assert!(reordered.find("brief").unwrap() < reordered.find("Claude").unwrap());
    assert!(!reordered.contains("41%"));
    let warm = fs::read_to_string(&cache).unwrap();
    assert!(warm.ends_with("\nstyle\nmodel\n"));
    let other = d.join("custom");
    fs::write(&other, "[statusline]\nblocks=['context']").unwrap();
    let custom = line(&[("ORCH_CONFIG", other.to_str().unwrap())]);
    assert_eq!(custom, "\x1b[0;37m41%\x1b[0m\n");
    assert_eq!(fs::read_to_string(&cache).unwrap(), warm);
    assert_eq!(line(&[("ORCH_STATUSLINE_BLOCKS", "context")]), custom);

    check_fallback(d, &config, &default);
}
fn check_fallback(d: &Path, config: &Path, default: &str) {
    let line = || render(d, &prompt(), &[]);
    fs::write(config, "[statusline]\nblocks=[]").unwrap();
    let sensor = d.join(".claude/context-usage/s");
    fs::remove_file(&sensor).unwrap();
    assert_eq!(line(), "\n");
    assert_eq!(fs::read_to_string(sensor).unwrap(), "41\n");
    fs::write(config, "[invalid").unwrap();
    assert_eq!(line(), default);
}
#[test]
fn cache_races() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let config = d.join(".claude/orchestration.toml");
    let cache = d.join(".orch/state/usage/statusline-blocks");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let set = |name: &str, nanos| {
        fs::write(&config, format!("[statusline]\nblocks=['{name}']")).unwrap();
        fs::File::open(&config)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH + Duration::new(1_800_000_000, nanos))
            .unwrap();
    };
    let line = || render(d, &prompt(), &[]);
    set("model", 100_000);
    assert!(line().contains("Claude"));
    let stale = fs::read_to_string(&cache).unwrap();
    assert_eq!(line(), "\x1b[38;2;217;119;87mClaude\x1b[0m\n");
    set("style", 200_000);
    assert!(line().contains("brief"));
    fs::write(&cache, stale).unwrap();
    assert!(line().contains("brief"));
    fs::remove_file(&cache).unwrap();
    fs::create_dir(&cache).unwrap();
    assert!(line().contains("brief"));
    assert!(cache.is_dir());
}

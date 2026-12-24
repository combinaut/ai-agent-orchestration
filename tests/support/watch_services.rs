use super::*;
#[test]
fn usage_handles_large_directories_and_retains_fractional_readings() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let samples = root.join(".claude/context-usage");
    fs::create_dir_all(&samples).unwrap();
    for n in 0..15_000 {
        fs::write(
            samples.join(format!("{n}.usage")),
            r#"{"seven_day_pct":42}"#,
        )
        .unwrap();
    }
    let cache = root.join(".claude/coordinator/usage-cache.json");
    fs::create_dir_all(cache.parent().unwrap()).unwrap();
    let now = jiff::Timestamp::now().as_duration().as_secs_f64() + 0.25;
    let reading = serde_json::json!([{"label":"Weekly","used":13,"reset":now+300_000.,"duration":604_800,"observed":now-1.}]);
    fs::write(
        &cache,
        serde_json::json!({"gemini_probed_at":now-1.,"limits":{"codex":reading,"gemini":reading}})
            .to_string(),
    )
    .unwrap();
    run(root, "usage");
    let data: serde_json::Value = serde_json::from_slice(&fs::read(cache).unwrap()).unwrap();
    assert_eq!(data["limits"]["claude"][0]["used"], 42.0);
    assert_eq!(data["limits"]["codex"][0]["used"], 13.0);
    assert_eq!(data["limits"]["gemini"][0]["used"], 13.0);
    assert_eq!(data["gemini_probed_at"], now - 1.);
}
#[test]
fn usage_failure_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join(".claude/coordinator/usage-cache.json")).unwrap();
    for _ in 0..3 {
        assert!(!watch(root, "usage").status().unwrap().success());
    }
    run(root, "inbox");
    assert!(
        fs::read_to_string(root.join("coordinator-feed.log"))
            .unwrap()
            .contains("usage read failed")
    );
}
#[test]
fn answers_polls_quota_only_when_enabled() {
    check_quota(false);
    check_quota(true);
}

fn check_quota(enabled: bool) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let samples = root.join(".claude/context-usage");
    fs::create_dir_all(&samples).unwrap();
    let reset = jiff::Timestamp::now().as_second() + 300_000;
    fs::write(
        samples.join("test.usage"),
        format!(r#"{{"seven_day_pct":90,"seven_day_resets_at":{reset}}}"#),
    )
    .unwrap();
    let script = root.join("herdr");
    fs::write(&script, "#!/bin/sh\necho \"$*\" >> \"$HOME/calls\"\nexit 1").unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
    for _ in 0..2 {
        let result = watch(root, "answers")
            .env("HERDR_ENV", "1")
            .env("HERDR_SOCKET_PATH", root.join("socket"))
            .env("ORCH_HERDR_QUOTA_POPUP", if enabled { "1" } else { "0" })
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    let calls = fs::read_to_string(root.join("calls")).unwrap_or_default();
    assert_eq!(
        calls.matches("combinaut.quota").count(),
        usize::from(enabled),
        "{calls}"
    );
}

#[test]
fn looping_service_caps_stderr_between_passes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let log = root.join(".orch/logs/watchers/hog.stderr");
    fs::create_dir_all(log.parent().unwrap()).unwrap();
    let stderr = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .unwrap();
    fake_hog(root);
    let result = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .args(["watch", "hog", "--state-dir"])
        .arg(root)
        .args(["--interval", "1"])
        .env("WATCHER_STDERR_MAX_BYTES", "1")
        .stderr(stderr)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert_eq!(fs::read_to_string(root.join("size")).unwrap().trim(), "0");
}

fn fake_hog(root: &Path) {
    let script = root.join("ps");
    fs::write(
        &script,
        r#"#!/bin/sh
if [ -f "$HOME/first" ]; then
  /usr/bin/wc -c < "$HOME/.orch/logs/watchers/hog.stderr" > "$HOME/size"
  kill -TERM "$ORCH_WATCH_PID"
else
  echo first > "$HOME/first"
fi
exit 1"#,
    )
    .unwrap();
    fs::set_permissions(script, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn pulls_survive_missing_agent_list() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fake_pulls(root);
    let db = Connection::open(root.join("state.db")).unwrap();
    db.execute_batch(include_str!("../../src/external/watch/schema.sql"))
        .unwrap();
    db.execute(
        "INSERT INTO scans VALUES('pulls',?,?)",
        rusqlite::params![
            jiff::Timestamp::now().as_second(),
            r#"{"seq":1,"active":{},"since":{"baseline":1},"before":{"owners":{"branch":"w"}}}"#
        ],
    )
    .unwrap();
    let out = watch(root, "pulls")
        .env("ORCH_PR_AUTHOR", "me")
        .env("HERDR_BIN_PATH", root.join("herdr"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let state: String = db
        .query_row("SELECT data FROM scans WHERE mode='pulls'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(data["before"]["owners"]["branch"], "w");
    assert_eq!(data["before"]["reported_unreadable"][0], "owners");
}

fn fake_pulls(root: &Path) {
    for (name, body) in [
        (
            "herdr",
            r#"case "$1" in
workspace) echo '{"result":{"workspaces":[{"workspace_id":"w","worktree":{"repo_root":"/fake"}}]}}';;
pane) echo '{"result":{"panes":[]}}';;
*) echo '{"result":{}}';;
esac"#,
        ),
        ("git", "echo git@github.com:acme/app.git"),
        (
            "gh",
            r#"echo '{"data":{"viewer":{"login":"me"},"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}'"#,
        ),
    ] {
        let path = root.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
}

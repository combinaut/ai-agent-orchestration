//! Watcher interoperability with temporary homes and isolated provider executables.
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

const CODEX: &str = r#"read -r line
echo '{"id":1,"result":{}}'
read -r ready
read -r request
echo '{"method":"notice"}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":10080,"usedPercent":13,"resetsAt":4102444800}}}}'"#;
const GEMINI: &str = r#"echo hit >> "$HOME/hits"
echo '{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"window":"weekly","remaining_fraction":0.5,"reset_time":"2100-01-01T00:00:00Z"}]}]}}}'"#;
const CACHE: &str = ".claude/coordinator/usage-cache.json";

fn tool(home: &Path, name: &str, body: &str) {
    let path = home.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

fn command(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.args(["watch", "usage", "--once"]);
    let paths = std::env::var_os("PATH").unwrap();
    let dirs = std::env::split_paths(&paths).filter(|p| !p.ends_with("mise/shims"));
    let path = std::env::join_paths(std::iter::once(home.to_path_buf()).chain(dirs)).unwrap();
    cmd.env_clear().env("HOME", home).env("PATH", path);
    cmd
}

fn collect(home: &Path) -> Value {
    let output = command(home).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut cache: Value = serde_json::from_slice(&fs::read(home.join(CACHE)).unwrap()).unwrap();
    assert!(cache["gemini_probed_at"].is_number());
    cache["gemini_probed_at"] = Value::Null;
    for p in ["claude", "gemini", "codex"] {
        if let Some(w) = cache["limits"][p].get_mut(0) {
            w["observed"] = Value::Null;
            normalize_numbers(w);
        }
    }
    cache
}

#[test]
fn matching_collections_and_shared_throttle() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    tool(home, "codex", CODEX);
    tool(home, "agy", GEMINI);
    let mut old: Value = serde_json::from_str(include_str!("fixtures/usage/watch.json")).unwrap();
    for p in ["claude", "gemini", "codex"] {
        normalize_numbers(&mut old["limits"][p][0]);
    }
    assert_eq!(collect(home), old);
    assert_eq!(collect(home), old);
    assert_eq!(fs::read_to_string(home.join("hits")).unwrap(), "hit\n");
    fs::remove_file(home.join(CACHE)).unwrap();
    let new = collect(home);
    assert_eq!(new["limits"]["gemini"][0]["used"], 50.);
    assert_eq!(new["limits"]["codex"][0]["used"], 13.);
    assert_eq!(collect(home), new);
    assert_eq!(fs::read_to_string(home.join("hits")).unwrap(), "hit\nhit\n");
}

#[test]
fn busy_collectors_skip_probes() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = home.join(CACHE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lock = fs::File::create(path.with_extension("lock")).unwrap();
    lock.lock().unwrap();
    tool(home, "codex", "echo hit >> \"$HOME/hits\"");
    tool(home, "agy", GEMINI);
    assert!(command(home).status().unwrap().success());
    assert!(!home.join("hits").exists());
    assert!(!path.exists());
}

#[test]
fn disabled_collection_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let cfg = home.join("settings.toml");
    fs::write(&cfg, "herdr.usage_auto_refresh=false\n").unwrap();
    assert!(
        command(home)
            .env("ORCH_CONFIG", cfg)
            .env("PATH", home)
            .status()
            .unwrap()
            .success()
    );
    assert!(!home.join(".claude").exists());
}

#[test]
fn oversized_probe_keeps_saved_reading() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    tool(home, "codex", CODEX);
    tool(home, "agy", GEMINI);
    let expected = collect(home);
    let mut cache: Value = serde_json::from_slice(&fs::read(home.join(CACHE)).unwrap()).unwrap();
    cache["gemini_probed_at"] = 1.into();
    fs::write(home.join(CACHE), cache.to_string()).unwrap();
    tool(
        home,
        "agy",
        "/bin/dd if=/dev/zero bs=65536 count=32 | /usr/bin/tr '\\000' ' '; echo '{\"status\":\"SUCCESS\",\"command\":{\"name\":\"usage\",\"data\":{\"groups\":[]}}}'",
    );
    assert_eq!(collect(home), expected);
}

fn normalize_numbers(w: &mut Value) {
    for key in ["duration", "used", "reset"] {
        if let Some(v) = w[key].as_f64() {
            w[key] = v.into();
        }
    }
}

#[test]
fn indexed_rollout_from_older_thread() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    tool(home, "codex", "exit 1");
    tool(home, "agy", "exit 1");
    let root = home.join(".codex");
    let sessions = root.join("sessions/2020/01/01");
    fs::create_dir_all(&sessions).unwrap();
    let file = sessions.join("rollout-test.jsonl");
    let now = std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .unwrap()
        .as_secs();
    let row = serde_json::json!({"timestamp":now,"payload":{"type":"token_count","rate_limits":{"primary":{"window_minutes":10080,"used_percent":44,"resets_at":now+3600}}}});
    fs::write(&file, row.to_string()).unwrap();
    let db = rusqlite::Connection::open(root.join("state_5.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TABLE threads(rollout_path TEXT, archived INTEGER, updated_at INTEGER)",
    )
    .unwrap();
    db.execute(
        "INSERT INTO threads VALUES (?,0,?)",
        rusqlite::params![file.to_str().unwrap(), i64::try_from(now).unwrap()],
    )
    .unwrap();
    let rust = collect(home);
    assert_eq!(rust["limits"]["codex"][0]["used"], 44.);
    assert_eq!(
        rust["limits"]["codex"][0]["reset"],
        f64::from(u32::try_from(now + 3600).unwrap())
    );
}

#[test]
fn interrupted_probe_does_not_publish() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    tool(
        home,
        "codex",
        "read -r hello\nkill -TERM \"$PPID\"\nread -r request",
    );
    tool(home, "agy", GEMINI);
    let status = command(home).status().unwrap();
    assert_eq!(status.code(), Some(143));
    assert!(!home.join(CACHE).exists());
    assert!(!home.join("hits").exists());
}

#[test]
fn migrated_usage_cache_keeps_its_alias() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    tool(home, "codex", CODEX);
    tool(home, "agy", GEMINI);
    let journal = home.join(".orch/setup/journal");
    fs::create_dir_all(&journal).unwrap();
    fs::write(journal.join("complete"), "1").unwrap();
    let alias = home.join(CACHE);
    let current = home.join(".orch/state/usage/usage-cache.json");
    fs::create_dir_all(alias.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&current, &alias).unwrap();
    collect(home);
    assert_eq!(fs::read_link(alias).unwrap(), current);
    assert!(current.is_file());
    assert!(current.with_extension("lock").is_file());
}

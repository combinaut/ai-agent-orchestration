//! Checks sweep evidence in an isolated checkout.
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn command(root: &Path, bin: &str) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(root)
        .env("HOME", root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CLAUDE_CONFIG_DIR", root)
        .env("CODEX_HOME", root)
        .env("AGY_HOME", root)
        .env("AGY_CONVERSATIONS_DIR", root);
    for (key, _) in std::env::vars_os() {
        if matches!(
            key.to_str(),
            Some(
                "GIT_DIR"
                    | "GIT_WORK_TREE"
                    | "GIT_INDEX_FILE"
                    | "GIT_COMMON_DIR"
                    | "GIT_CONFIG_COUNT"
                    | "GIT_CONFIG_PARAMETERS"
                    | "GIT_OBJECT_DIRECTORY"
            )
        ) {
            cmd.env_remove(key);
        }
    }
    cmd
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = command(root, "git")
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
fn checkout_and_transcript_stores() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    git(root, &["init", "-q"]);
    for name in ["base", "swept", "later"] {
        git(root, &["commit", "--allow-empty", "-qm", name]);
    }
    let head = git(root, &["rev-parse", "HEAD"]);
    let swept = git(root, &["rev-parse", "HEAD~"]);
    let base = git(root, &["rev-parse", "HEAD~2"]);
    let run = |args: &[&str], status| run_check(root, args, status);
    assert!(run(&[], 1).contains("--head"));
    let args = ["--head", &head, "--session", "worker"];
    run(&args, 1);
    let write = |ids: &[&str]| {
        fs::write(
            root.join("record"),
            json!({"head":swept,"base":base,"validator_ids":ids,"findings":ids.len()}).to_string(),
        )
        .unwrap();
    };
    write(&[]);
    assert!(run(&args, 0).contains("later"));
    assert!(run(&["--head", &head, "--exact"], 1).contains("swept commit differs from exact head"));
    assert!(run(&["--head", &base], 1).contains("not an ancestor of the PR head"));
    run(&["--head", &head, "--base", &swept], 1);
    run(&["--head", &"0".repeat(40)], 1);
    write(&["c"]);
    put_json(
        root,
        ".claude/projects/p/worker/subagents/agent-c.jsonl",
        &json!({"type":"user","message":{"content":format!("finalize-sweep validator {swept}")}}),
    );
    let out = command(root, env!("CARGO_BIN_EXE_orch"))
        .env_remove("HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .args(["sweep", "check", "--record", "record"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("no supported transcript")
    );
    check_script(root, &swept, &base, &args);
    stores(root, &swept, &args, write);
}

fn run_check(root: &Path, args: &[&str], status: i32) -> String {
    let out = command(root, env!("CARGO_BIN_EXE_orch"))
        .args(["sweep", "check", "--record", "record"])
        .args(args)
        .output()
        .unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(status), "{error}");
    assert_eq!(error.lines().count(), usize::from(status != 0));
    if status == 0 {
        String::from_utf8(out.stdout).unwrap()
    } else {
        error
    }
}

fn check_script(root: &Path, swept: &str, base: &str, args: &[&str]) {
    let mut script: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sweep-check/record.json")).unwrap();
    script["head"] = json!(swept);
    script["tree"]["head"] = json!(swept);
    script["base"] = json!(base);
    fs::write(root.join("record"), script.to_string()).unwrap();
    fs::create_dir_all(root.join("projects/p")).unwrap();
    fs::write(root.join("projects/p/v.jsonl"), "{}").unwrap();
    assert!(run_check(root, args, 1).contains("validator v: no supported transcript"));
}

fn stores(root: &Path, swept: &str, args: &[&str], write: impl Fn(&[&str])) {
    let head = args[1];
    let codex = format!("/root/finalize_sweep_validator_{}", &swept[..12]);
    let uuid = "11111111-1111-1111-1111-111111111111";
    write(&["c", &codex, "a", uuid]);
    assert!(run_check(root, &["--head", head, "--no-transcripts"], 0).contains("attestation only"));
    let brief = format!("finalize-sweep validator {swept}\nsession: worker");
    put_json(
        root,
        "projects/p/worker/subagents/agent-c.jsonl",
        &json!({"type":"user","message":{"content":brief}}),
    );
    let rollout = "sessions/day/rollout-c.jsonl";
    let metadata = |parent: &str| json!({"payload":{"source":{"subagent":{"thread_spawn":{"parent_thread_id":parent,"agent_path":codex}}}}});
    put_json(root, rollout, &metadata("other"));
    let brain = "brain/a/.system_generated/logs/transcript_full.jsonl";
    put_json(root, brain, &json!({"type":"USER_INPUT","content":brief}));
    let bytes = seed_database(root, uuid, &brief);
    run_check(root, args, 1);
    put_json(root, rollout, &metadata("worker"));
    run_check(root, args, 0);

    check_rollouts(root, args, rollout, metadata);
    check_database(root, args, uuid, &bytes);
    #[cfg(unix)]
    check_brain_link(root, brain, args, write);
}
#[cfg(unix)]
fn check_brain_link(root: &Path, brain: &str, args: &[&str], write: impl Fn(&[&str])) {
    write(&["a"]);
    let file = root.join(brain);
    fs::rename(&file, root.join("outside")).unwrap();
    std::os::unix::fs::symlink(root.join("outside"), file).unwrap();
    run_check(root, args, 1);
}

fn seed_database(root: &Path, uuid: &str, brief: &str) -> Vec<u8> {
    let db = rusqlite::Connection::open(root.join(format!("{uuid}.db"))).unwrap();
    db.execute(
        "CREATE TABLE steps(idx INTEGER PRIMARY KEY,step_payload BLOB)",
        [],
    )
    .unwrap();
    let n = u8::try_from(brief.len()).unwrap();
    let bytes = [&[0x9a, 1, n + 2, 0x12, n][..], brief.as_bytes()].concat();
    db.execute("INSERT INTO steps VALUES(0,?1)", [&bytes])
        .unwrap();
    bytes
}

fn check_rollouts(
    root: &Path,
    args: &[&str],
    rollout: &str,
    metadata: impl Fn(&str) -> serde_json::Value,
) {
    let moved = |a: &str, b: &str| fs::rename(root.join(a), root.join(b)).unwrap();
    for (visible, hidden) in [
        ("projects/p", "projects/.p"),
        ("sessions/day", "sessions/.day"),
    ] {
        moved(visible, hidden);
        assert!(run_check(root, args, 1).contains("no supported transcript"));
        moved(hidden, visible);
    }
    let mut wrong_path = metadata("worker");
    wrong_path["payload"]["source"]["subagent"]["thread_spawn"]["agent_path"] =
        json!("/root/other");
    put_json(root, rollout, &wrong_path);
    assert!(run_check(root, args, 1).contains("no supported transcript"));
    put_json(root, rollout, &metadata("worker"));
}

fn check_database(root: &Path, args: &[&str], uuid: &str, bytes: &[u8]) {
    #[cfg(unix)]
    {
        let path = root.join(format!("{uuid}.db"));
        let outside = root.join("outside.db");
        put_json(
            root,
            &format!("projects/p/worker/subagents/agent-{uuid}.jsonl"),
            &json!({"type":"user","message":{"content":std::str::from_utf8(&bytes[5..]).unwrap()}}),
        );
        fs::rename(&path, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        assert!(run_check(root, args, 1).contains("database is a symbolic link"));
        fs::rename(outside, path).unwrap();
    }
    let db = rusqlite::Connection::open(root.join(format!("{uuid}.db"))).unwrap();
    db.execute("UPDATE steps SET idx=1", []).unwrap();
    db.execute(
        "INSERT INTO steps VALUES(0,?1)",
        [vec![8_u8, 100, 146, 7, 3, 10, 1, 65]],
    )
    .unwrap();
    assert!(run_check(root, args, 1).contains("kind 100, expected 101"));
    db.execute("DELETE FROM steps WHERE idx=1", []).unwrap();
    for extra in [bytes.to_vec(), vec![8, 101, 146, 7, 3, 10, 1, 65]] {
        let payload = [bytes.to_vec(), extra].concat();
        db.execute("UPDATE steps SET step_payload=?1", [payload])
            .unwrap();
        assert!(run_check(root, args, 1).contains("ambiguous agy conversation step"));
    }
    db.execute("UPDATE steps SET step_payload=NULL", [])
        .unwrap();
    run_check(root, args, 1);
}

fn put_json(root: &Path, path: &str, value: &serde_json::Value) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, value.to_string()).unwrap();
}

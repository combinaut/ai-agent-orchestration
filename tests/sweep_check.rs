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
    let run = |args: &[&str], status| {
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
    };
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
    let mut script: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sweep-check/record.json")).unwrap();
    script["head"] = json!(swept);
    script["tree"]["head"] = json!(swept);
    script["base"] = json!(base);
    fs::write(root.join("record"), script.to_string()).unwrap();
    fs::create_dir_all(root.join("projects/p")).unwrap();
    fs::write(root.join("projects/p/v.jsonl"), "{}").unwrap();
    assert!(run(&args, 1).contains("validator v: no supported transcript"));
    stores(root, &swept, &args, run, write);
}

fn stores(
    root: &Path,
    swept: &str,
    args: &[&str],
    run: impl Fn(&[&str], i32) -> String,
    write: impl Fn(&[&str]),
) {
    let head = args[1];
    let codex = format!("/root/finalize_sweep_validator_{}", &swept[..12]);
    let uuid = "11111111-1111-1111-1111-111111111111";
    write(&["c", &codex, "a", uuid]);
    assert!(run(&["--head", head, "--no-transcripts"], 0).contains("attestation only"));
    let brief = format!("finalize-sweep validator {swept}\nsession: worker");
    let put = |path: &str, value: serde_json::Value| {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    };
    put(
        "projects/p/worker/subagents/agent-c.jsonl",
        json!({"type":"user","message":{"content":brief}}),
    );
    let rollout = "sessions/day/rollout-c.jsonl";
    let metadata = |parent: &str| json!({"payload":{"source":{"subagent":{"thread_spawn":{"parent_thread_id":parent,"agent_path":codex}}}}});
    put(rollout, metadata("other"));
    let brain = "brain/a/.system_generated/logs/transcript_full.jsonl";
    put(brain, json!({"type":"USER_INPUT","content":brief}));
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
    run(args, 1);
    put(rollout, metadata("worker"));
    run(args, 0);
    drop(db);
    let moved = |a: &str, b: &str| fs::rename(root.join(a), root.join(b)).unwrap();
    for (visible, hidden) in [
        ("projects/p", "projects/.p"),
        ("sessions/day", "sessions/.day"),
    ] {
        moved(visible, hidden);
        assert!(run(args, 1).contains("no supported transcript"));
        moved(hidden, visible);
    }
    let mut wrong_path = metadata("worker");
    wrong_path["payload"]["source"]["subagent"]["thread_spawn"]["agent_path"] =
        json!("/root/other");
    put(rollout, wrong_path);
    assert!(run(args, 1).contains("no supported transcript"));
    put(rollout, metadata("worker"));
    #[cfg(unix)]
    {
        let path = root.join(format!("{uuid}.db"));
        let outside = root.join("outside.db");
        fs::rename(&path, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        assert!(run(args, 1).contains("no supported transcript"));
        fs::rename(outside, path).unwrap();
    }
    let db = rusqlite::Connection::open(root.join(format!("{uuid}.db"))).unwrap();
    for extra in [bytes.clone(), vec![8, 101, 146, 7, 3, 10, 1, 65]] {
        let payload = [bytes.clone(), extra].concat();
        db.execute("UPDATE steps SET step_payload=?1", [payload])
            .unwrap();
        assert!(run(args, 1).contains("ambiguous agy conversation step"));
    }
    db.execute("UPDATE steps SET step_payload=NULL", [])
        .unwrap();
    run(args, 1);
    #[cfg(unix)]
    {
        write(&["a"]);
        let file = root.join(brain);
        fs::rename(&file, root.join("outside")).unwrap();
        std::os::unix::fs::symlink(root.join("outside"), file).unwrap();
        run(args, 1);
    }
}

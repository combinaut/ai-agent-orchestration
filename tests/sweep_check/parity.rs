use super::*;
use std::{os::unix::fs::symlink, process::Command, time::UNIX_EPOCH};

#[test]
fn record_alias_checks_and_reports_one_error() {
    let c = Checkout::new();
    let alias = c.dir.path().join("orch-sweep-record");
    symlink(env!("CARGO_BIN_EXE_orch"), &alias).unwrap();
    let invoke = || {
        let mut cmd = Command::new(&alias);
        cmd.env_clear()
            .env("HOME", c.dir.path())
            .env("PATH", "/usr/bin:/bin")
            .current_dir(c.dir.path());
        cmd
    };
    for arg in ["bogus", "bad\nsub"] {
        assert!(run(invoke().arg(arg), 1).starts_with("ERROR:"));
    }
    c.record(&[]);
    run(
        invoke().args(["check", "--record", "record", "--head", &c.head]),
        0,
    );
    c.record(&["c"]);
    refuses(c.checker().args(["--head", &c.head]), "--session");
    c.claude("projects/p", "c");
    run(&mut c.check(), 0);
    refuses(
        c.checker().args(["--head", &c.head, "--session", "other"]),
        "no supported",
    );
    let path = c
        .dir
        .path()
        .join("projects/p/worker/subagents/agent-c.jsonl");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    refuses(&mut c.check(), "not a regular file");
}

#[test]
fn codex_task_name_accepts_fresh_encrypted_child() {
    let c = Checkout::new();
    let id = format!("/root/finalize_sweep_validator_{}", &c.swept[..12]);
    c.record(&[&id]);
    let meta = |spawn: serde_json::Value| json!({"type":"session_meta","payload":{"source":{"subagent":{"thread_spawn":spawn}}}});
    c.put("sessions/day/rollout-malformed.jsonl", &meta(json!([])));
    refuses(&mut c.check(), "no supported");
    let header = meta(json!({"parent_thread_id":"worker","agent_path":id}));
    let text = format!("{header}\n{}", json!({"encrypted_content":"opaque"}));
    let old = c.dir.path().join("sessions/day/rollout-0-old.jsonl");
    fs::write(&old, &text).unwrap();
    fs::File::open(old)
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    refuses(&mut c.check(), "before commit");
    fs::write(c.dir.path().join("sessions/day/rollout-z-new.jsonl"), text).unwrap();
    run(&mut c.check(), 0);
}

#[test]
fn brain_storage_is_confined_and_deep_input_fails_once() {
    let c = Checkout::new();
    let row = json!({"type":"USER_INPUT","content":c.brief()});
    c.record(&["a"]);
    c.put(BRAIN, &row);
    fs::write(
        c.dir.path().join(BRAIN),
        format!("{}{}", "[".repeat(100_000), "]".repeat(100_000)),
    )
    .unwrap();
    assert!(run(&mut c.check(), 1).starts_with("ERROR:"));
    let outside = tempfile::Builder::new()
        .prefix("brain-")
        .tempdir_in("/tmp")
        .unwrap();
    fs::create_dir_all(outside.path().join(".system_generated/logs")).unwrap();
    fs::write(
        outside
            .path()
            .join(".system_generated/logs/transcript_full.jsonl"),
        row.to_string(),
    )
    .unwrap();
    c.record(&[outside.path().to_str().unwrap()]);
    refuses(&mut c.check(), "no supported");
}

#[test]
fn script_transcripts_require_runtime_root_and_regular_paths() {
    let c = Checkout::new();
    let mut script: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/sweep-check/record.json")).unwrap();
    script["head"] = json!(c.swept);
    script["base"] = json!(c.base);
    script["tree"]["head"] = json!(c.swept);
    let path = BRAIN.replace("/a/", "/v/");
    let row = json!({"type":"USER_INPUT","content":c.brief()});
    c.put(&path, &row);
    for family in ["claude", "codex"] {
        script["runtime"] = json!(family);
        c.put("record", &script);
        refuses(&mut c.check(), "validator v: no supported");
    }
    script["runtime"] = json!("agy");
    c.put("record", &script);
    c.put("projects/p/v.jsonl", &row);
    refuses(
        c.check().env("AGY_HOME", c.dir.path().join("empty")),
        "validator v: no supported",
    );
    let file = c.dir.path().join(path);
    let outside = c.dir.path().join("outside");
    fs::rename(&file, &outside).unwrap();
    symlink(outside, &file).unwrap();
    refuses(&mut c.check(), "validator v: no supported");
    let brain = c.dir.path().join("brain/v");
    let dest = c.dir.path().join("elsewhere");
    fs::remove_file(&file).unwrap();
    fs::write(&file, row.to_string()).unwrap();
    fs::rename(&brain, &dest).unwrap();
    symlink(dest, brain).unwrap();
    refuses(&mut c.check(), "validator v: no supported");
}

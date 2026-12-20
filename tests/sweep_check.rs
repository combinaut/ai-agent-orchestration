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

const UUID: &str = "11111111-1111-1111-1111-111111111111";
const BRAIN: &str = "brain/a/.system_generated/logs/transcript_full.jsonl";

struct Checkout {
    dir: tempfile::TempDir,
    head: String,
    swept: String,
    base: String,
}

impl Checkout {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q"]);
        for name in ["base", "swept", "later"] {
            git(root, &["commit", "--allow-empty", "-qm", name]);
        }
        let history = git(root, &["rev-list", "HEAD"]);
        let mut shas = history.lines().map(String::from);
        Self {
            dir,
            head: shas.next().unwrap(),
            swept: shas.next().unwrap(),
            base: shas.next().unwrap(),
        }
    }

    fn put(&self, path: &str, value: &serde_json::Value) {
        let file = self.dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }

    fn record(&self, ids: &[&str]) {
        self.put(
            "record",
            &json!({"head":self.swept,"base":self.base,"validator_ids":ids,"findings":ids.len()}),
        );
    }

    fn brief(&self) -> String {
        format!("finalize-sweep validator {}\nsession: worker", self.swept)
    }

    fn claude(&self, project: &str, id: &str) {
        self.put(
            &format!("{project}/worker/subagents/agent-{id}.jsonl"),
            &json!({"type":"user","message":{"content":self.brief()}}),
        );
    }

    fn checker(&self) -> Command {
        let mut cmd = command(self.dir.path(), env!("CARGO_BIN_EXE_orch"));
        cmd.args(["sweep", "check", "--record", "record"]);
        cmd
    }

    fn check(&self) -> Command {
        let mut cmd = self.checker();
        cmd.args(["--head", &self.head, "--session", "worker"]);
        cmd
    }

    fn database(&self) -> rusqlite::Connection {
        let db = rusqlite::Connection::open(self.dir.path().join(format!("{UUID}.db"))).unwrap();
        db.execute(
            "CREATE TABLE steps(idx INTEGER PRIMARY KEY,step_payload BLOB)",
            [],
        )
        .unwrap();
        db
    }
}

fn run(cmd: &mut Command, status: i32) -> String {
    let out = cmd.output().unwrap();
    let error = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(status), "{cmd:?}: {error}");
    assert_eq!(error.lines().count(), usize::from(status != 0));
    if status == 0 {
        String::from_utf8(out.stdout).unwrap()
    } else {
        error
    }
}

fn refuses(cmd: &mut Command, reason: &str) {
    let error = run(cmd, 1);
    assert!(error.contains(reason), "{error} lacks {reason}");
}

#[test]
fn checkout_history() {
    let c = Checkout::new();
    let usage = run(&mut c.checker(), 1);
    assert!(usage.contains("--head") && !usage.contains(r"\n"));
    refuses(&mut c.check(), "no sweep record");
    c.record(&[]);
    assert!(run(&mut c.check(), 0).contains("later"));
    refuses(
        c.check().arg("--exact"),
        "swept commit differs from exact head",
    );
    refuses(
        c.checker().args(["--head", &c.base]),
        "not an ancestor of the PR head",
    );
    refuses(c.check().args(["--base", &c.swept]), "expected");
    refuses(
        c.checker().args(["--head", &"0".repeat(40)]),
        "cannot resolve",
    );
}

#[test]
fn default_store_requires_home() {
    let c = Checkout::new();
    c.record(&["c"]);
    c.claude(".claude/projects/p", "c");
    refuses(
        c.check().env_remove("HOME").env_remove("CLAUDE_CONFIG_DIR"),
        "no supported transcript",
    );
}

#[test]
fn script_uses_only_its_runtime() {
    let c = Checkout::new();
    c.put("projects/p/v.jsonl", &json!({}));
    c.put(
        "sessions/day/rollout-wrong.jsonl",
        &json!({"payload":{"id":"other"}}),
    );
    for family in ["agy", "codex"] {
        let mut script: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/sweep-check/record.json")).unwrap();
        script["head"] = json!(c.swept);
        script["tree"]["head"] = json!(c.swept);
        script["base"] = json!(c.base);
        script["runtime"] = json!(family);
        c.put("record", &script);
        refuses(&mut c.check(), "validator v: no supported transcript");
    }
}

#[test]
fn child_rollouts() {
    let c = Checkout::new();
    let codex = format!("/root/finalize_sweep_validator_{}", &c.swept[..12]);
    c.record(&[&codex]);
    let metadata = |parent: &str, path: &str| json!({"payload":{"source":{"subagent":{"thread_spawn":{"parent_thread_id":parent,"agent_path":path}}}}});
    c.put("sessions/.day/rollout-c.jsonl", &metadata("worker", &codex));
    refuses(&mut c.check(), "no supported transcript");
    for (parent, path) in [("other", codex.as_str()), ("worker", "/other")] {
        c.put("sessions/day/rollout-c.jsonl", &metadata(parent, path));
        refuses(&mut c.check(), "no supported transcript");
    }
    c.put("sessions/day/rollout-c.jsonl", &metadata("worker", &codex));
    run(&mut c.check(), 0);
}

#[test]
fn project_and_session() {
    let c = Checkout::new();
    c.record(&["c"]);
    assert!(run(c.check().arg("--no-transcripts"), 0).contains("attestation only"));
    c.claude("projects/.p", "c");
    refuses(&mut c.check(), "no supported transcript");
    c.claude("projects/p", "c");
    refuses(
        c.checker()
            .args(["--head", &c.head, "--session", "bad/session"]),
        "--session <worker session id> is required",
    );
    run(&mut c.check(), 0);
}

#[test]
fn brain_store() {
    let c = Checkout::new();
    c.record(&["a"]);
    c.put(BRAIN, &json!({"type":"USER_INPUT","content":c.brief()}));
    run(&mut c.check(), 0);
    let path = c.dir.path().join(BRAIN);
    let outside = c.dir.path().join("outside");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(outside, path).unwrap();
    refuses(&mut c.check(), "no supported transcript");
}

fn payload(brief: &str, system: bool) -> Vec<u8> {
    let n = u8::try_from(brief.len()).unwrap();
    let mut bytes = if system {
        vec![8, 101, 146, 7, n + 2, 10, n]
    } else {
        vec![154, 1, n + 2, 18, n]
    };
    bytes.extend(brief.as_bytes());
    bytes
}

#[test]
fn database_vetoes_claude() {
    let c = Checkout::new();
    c.record(&[UUID]);
    c.claude("projects/p", UUID);
    run(&mut c.check(), 0);
    let db = c.database();
    db.execute("INSERT INTO steps VALUES(0,NULL)", []).unwrap();
    refuses(&mut c.check(), "step payload is not a blob");
    db.execute(
        "UPDATE steps SET step_payload=?1",
        [payload(&c.brief(), false)],
    )
    .unwrap();
    drop(db);
    let path = c.dir.path().join(format!("{UUID}.db"));
    let outside = c.dir.path().join("outside.db");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(outside, path).unwrap();
    refuses(&mut c.check(), "database is a symbolic link");
}

#[test]
fn conversation_steps() {
    let c = Checkout::new();
    c.record(&[UUID]);
    let db = c.database();
    let user = payload(&c.brief(), false);
    let system = payload(&c.brief(), true);
    db.execute("INSERT INTO steps VALUES(1,?1)", [&system])
        .unwrap();
    refuses(&mut c.check(), "missing agy conversation brief");
    db.execute("UPDATE steps SET step_payload=?1", [&user])
        .unwrap();
    run(&mut c.check(), 0);
    let mut wrong = system.clone();
    wrong[1] = 100;
    db.execute("INSERT INTO steps VALUES(0,?1)", [wrong])
        .unwrap();
    refuses(&mut c.check(), "kind 100, expected 101");
    db.execute("DELETE FROM steps WHERE idx=1", []).unwrap();
    for extra in [payload("A", false), payload("A", true)] {
        db.execute(
            "UPDATE steps SET step_payload=?1",
            [[extra, user.clone()].concat()],
        )
        .unwrap();
        refuses(&mut c.check(), "ambiguous agy conversation step");
    }
    db.execute("UPDATE steps SET step_payload=NULL", [])
        .unwrap();
    refuses(&mut c.check(), "step payload is not a blob");
}

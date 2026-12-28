use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{ffi::OsStr, path::PathBuf, process::Output};
pub(super) const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const OFF: &str = "finalize_commands=[]";
pub(super) const DISPUTE: &str = "Sweep dispute 7/F: unchanged from base";
pub(super) struct Fixture {
    pub root: tempfile::TempDir,
    pub records: PathBuf,
    pub data: Value,
    pub env: Vec<(&'static str, String)>,
}

pub(super) fn record() -> Value {
    serde_json::from_str(include_str!("../fixtures/sweep-check/record.json")).unwrap()
}
pub(super) fn comment(id: u64, author: &str, data: &Value) -> Value {
    json!({"url":format!("{URL}#issuecomment-{id}"),"author":{"login":author},"user":{"login":author},"id":id,"body":format!("<!-- orch-sweep v1 -->\n<!-- orch-sweep-record\n{data}\n-->")})
}
impl Fixture {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for name in ["gh", "git", "herdr"] {
            symlink(env::current_exe().unwrap(), root.path().join(name)).unwrap();
        }
        let records = root
            .path()
            .join(".claude/coordinator/gates/acme/app/1")
            .join(HEAD);
        fs::create_dir_all(records.join("reviews")).unwrap();
        let data = json!({"submitted":[],"url":URL,"headRefOid":HEAD,"baseRefOid":BASE,"baseRefName":"main","author":{"login":"me"},"reviews":[{"id":"R","commit":{"oid":HEAD},"state":"APPROVED","author":{"login":"me"},"body":DISPUTE}],"comments":[comment(7,"me",&record())],"policy":"","viewer":{"login":"me"},"agent":{"agent":"codex","agent_session":{"value":"defender"}}});
        let f = Self {
            records,
            root,
            data,
            env: vec![],
        };
        f.save("author.json", "author");
        f.save("defend.json", "defender");
        f.save("reviews/R.json", "reviewer");
        f
    }
    pub(super) fn save(&self, name: &str, session: &str) {
        self.put(
            name,
            &json!({"head":HEAD,"kind":"codex","session":session,"event":"APPROVED"}),
        );
    }
    pub(super) fn put(&self, name: &str, data: &Value) {
        fs::write(self.records.join(name), data.to_string()).unwrap();
    }
    pub(super) fn remove(&self, name: &str) {
        fs::remove_file(self.records.join(name)).unwrap();
    }
    pub(super) fn command(&self, args: &[&str]) -> Command {
        let dir = self.root.path();
        fs::write(dir.join("data"), self.data.to_string()).unwrap();
        fs::write(dir.join("calls"), "").unwrap();
        let mut c = cmd(dir);
        c.env("CASE", dir)
            .env("ORCH_PR_AUTHOR", "me")
            .env(
                "GITHUB_POLL_STATE_DIR",
                tempfile::tempdir_in(dir).unwrap().keep(),
            )
            .args(args);
        for (key, value) in &self.env {
            c.env(key, value);
        }
        c
    }
    pub(super) fn calls(&self) -> String {
        fs::read_to_string(self.root.path().join("calls")).unwrap()
    }
    pub(super) fn run(&self, args: &[&str], code: i32) -> String {
        self.assert(self.command(args).output().unwrap(), code)
    }
    pub(super) fn assert(&self, out: Output, code: i32) -> String {
        assert_eq!(out.status.code(), Some(code), "{out:?} {}", self.calls());
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    }
}
pub(super) fn fake() {
    let dir = PathBuf::from(env::var_os("CASE").unwrap());
    let d: Value = serde_json::from_slice(&fs::read(dir.join("data")).unwrap()).unwrap();
    let args = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let mut log = fs::OpenOptions::new()
        .append(true)
        .open(dir.join("calls"))
        .unwrap();
    writeln!(log, "{args}").unwrap();
    if d["stall"].as_str().is_some_and(|s| args.contains(s)) {
        loop {
            std::thread::park();
        }
    }
    let program = env::args_os().next();
    if program
        .as_deref()
        .and_then(|arg| Path::new(arg).file_name())
        == Some(OsStr::new("git"))
    {
        return super::approval::git(&args, &d);
    }
    if args.starts_with("agent ") {
        println!("{}", json!({"result":{"agent":d["agent"]}}));
        return;
    }
    calls(&args, &d, &dir);
}
fn calls(args: &str, d: &Value, dir: &Path) {
    if args.starts_with("pr ") {
        if d["write"] == true {
            let state = PathBuf::from(env::var_os("GITHUB_POLL_STATE_DIR").unwrap());
            let lock = fs::File::open(state.join("github-write.lock")).unwrap();
            assert!(matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)));
        }
        if args.starts_with("pr view ") {
            println!("{d}");
        } else {
            println!("{args}");
        }
        return;
    }
    rest(args, d, dir);
}
fn rest(args: &str, d: &Value, dir: &Path) {
    if args.contains("/git/trees/") {
        assert!(args.ends_with(BASE));
        println!(
            "{}",
            json!({"tree":[{"path":".orchestration.toml","sha":BASE}]})
        );
    } else if args.contains("/git/blobs/") {
        println!(
            "{}",
            json!({"content":STANDARD.encode(format!("[review]\n{}",d["policy"].as_str().unwrap()))})
        );
    } else if args.contains("/compare/") {
        println!("{}", json!({"merge_base_commit":{"sha":BASE}}));
    } else if args == "api user" {
        if d["viewer"].is_null() {
            eprintln!("user endpoint unavailable");
            std::process::exit(1)
        }
        println!("{}", d["viewer"]);
    } else {
        super::approval::gh(args, d, dir);
    }
}

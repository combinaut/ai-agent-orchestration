use super::{Command, Path, URL, Value, env, fixture::Fixture, fs, json, symlink};
use std::path::PathBuf;
#[path = "agent.rs"]
mod agent;
pub(super) use agent::run as agent;

pub(super) struct Repo {
    f: Fixture,
    path: PathBuf,
    base: String,
    head: String,
}
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .env_clear()
        .env("HOME", dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
impl Repo {
    fn new() -> Self {
        let mut f = Fixture::new();
        let dir = f.root.path();
        fs::remove_file(dir.join("git")).unwrap();
        for tool in ["codex", "claude"] {
            symlink(env::current_exe().unwrap(), dir.join(tool)).unwrap();
        }
        let path = dir.join("repo");
        fs::create_dir_all(path.join("lib")).unwrap();
        git(&path, &["init", "-q"]);
        git(&path, &["commit", "--allow-empty", "-qm", "base"]);
        let base = git(&path, &["rev-parse", "HEAD"]);
        fs::write(path.join("*.txt"), "literal\n").unwrap();
        fs::write(path.join("lib/latin.txt"), b"caf\xe9 latin-1\n").unwrap();
        git(&path, &["add", "."]);
        git(&path, &["commit", "-qm", "change"]);
        let head = git(&path, &["rev-parse", "HEAD"]);
        f.data["comments"] = json!([{
            "user": {"login": "stranger"},
            "body": "Quoted diagnostic:\nSweep binding: not even JSON\nSweep binding: {\"worker_session\":\"someone else\"}"
        }]);
        Self {
            f,
            path,
            base,
            head,
        }
    }
    fn command(&self) -> Command {
        let home = self.f.root.path();
        let mut c = self.f.command(&[
            "sweep",
            "run",
            "--head",
            &self.head,
            "--base-ref",
            &self.base,
            "--pr",
            URL,
        ]);
        c.current_dir(&self.path)
            .env(
                "PATH",
                env::join_paths([home, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
            )
            .env("ORCH_PROVIDERS", "codex,claude")
            .env("ORCH_CODEX_SMART_MODEL", "gpt-test")
            .env("ORCH_CLAUDE_TIERS", "sonnet")
            .env("PYTHONPATH", "checkout")
            .env("PYTHONHOME", "checkout")
            .env("NODE_OPTIONS", "checkout")
            .env("CODEX_HOME", home)
            .env("CLAUDE_CONFIG_DIR", home);
        c
    }
    fn record(&self) -> PathBuf {
        self.f.root.path().join("record")
    }
    fn read(&self) -> Value {
        serde_json::from_slice(&fs::read(self.record()).unwrap()).unwrap()
    }
    fn verify(&self, code: i32, ci: bool) {
        self.attest("defender", code, ci);
    }
    fn attest(&self, session: &str, code: i32, ci: bool) {
        let mut c = self.f.command(&[
            "sweep",
            "check",
            "--head",
            &self.head,
            "--exact",
            "--session",
            session,
            "--record",
        ]);
        let home = self.f.root.path();
        c.arg(self.record())
            .current_dir(&self.path)
            .env("PATH", "/usr/bin:/bin")
            .env("CODEX_HOME", home)
            .env("CLAUDE_CONFIG_DIR", home);
        if ci {
            c.arg("--no-transcripts");
        }
        self.f.assert(c.output().unwrap(), code);
    }
}
pub(super) fn run() {
    let r = Repo::new();
    refusals::preflight(&r);
    round_trip(&r, true);
    round_trip(&r, false);
    parity::without_trailer(&r);
    refusals::failures();
    parity::run();
}

fn round_trip(r: &Repo, codex: bool) {
    let root = r.f.root.path();
    let mut cmd = r.command();
    cmd.arg("--record").arg(r.record());
    if !codex {
        cmd.env("ORCH_PROVIDERS", "claude").arg("--no-comment");
    }
    r.f.assert(cmd.output().unwrap(), 0);
    check_validator_prompt(root);
    let mut data = r.read();
    check_record(&data, codex, &r.base);
    if codex {
        check_codex_post(r, root);
    }
    for id in ["s0", "s1", "s2", "s3", "s4", "validator"] {
        let diff = fs::read_to_string(root.join(id)).unwrap();
        assert!(!Path::new(&diff).exists());
    }
    r.verify(0, false);
    let manual = json!({"head":r.head,"base":r.base,"findings":1,"validator_ids":["validator"]});
    fs::write(r.record(), manual.to_string()).unwrap();
    r.verify(1, false);
    data["validator_ids"] = json!(["forged"]);
    fs::write(r.record(), data.to_string()).unwrap();
    r.verify(1, false);
}

fn check_codex_post(r: &Repo, root: &Path) {
    use sha2::{Digest, Sha256};
    let post: Value = serde_json::from_slice(&fs::read(root.join("post")).unwrap()).unwrap();
    let posted = post["body"].as_str().unwrap();
    assert!(posted.contains(&r.head) && posted.ends_with("\n-->\n\n*(Generated using Codex)*\n"));
    let id = hex::encode(Sha256::digest(r.read().to_string()));
    let cache = format!(".cache/review-prs/sweeps/acme/app/1/{id}.json");
    assert!(root.join(cache).is_file());
    r.verify(0, true);
}

fn check_validator_prompt(root: &Path) {
    let path = root.join("validator-prompt");
    let prompt = fs::read_to_string(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(prompt.contains("Sweep binding: not even JSON"), "{prompt}");
}

#[path = "refusals.rs"]
mod refusals;
fn check_record(data: &Value, codex: bool, base: &str) {
    assert_eq!(data["runtime"], if codex { "codex" } else { "claude" });
    assert_eq!(data["model"], if codex { "gpt-test" } else { "sonnet" });
    assert_eq!(data["sweep_agents"], 5);
    assert_eq!(data["validators"], 1);
    assert_eq!(data["open_fix"], 1);
    assert_eq!(data["kind"], "full");
    assert_eq!(data["base"], base);
}

#[path = "sweep_parity.rs"]
pub(super) mod parity;

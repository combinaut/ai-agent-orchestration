//! Single-pass focus reports with isolated status, slot and workspace records.
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
const WAIT: &str = "## Waits on the user\n- a decision -> Coordinator\n";
const BUSY: &str = "idle_no_worker=none";
const IDLE: &str = "idle_no_worker=Agent::Tooling";

fn mode(path: &Path, bits: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(bits)).unwrap();
}
fn write(path: impl AsRef<Path>, text: impl AsRef<[u8]>) {
    let path = path.as_ref();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
struct Scan {
    tmp: tempfile::TempDir,
    cmd: Command,
}
impl Scan {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let exe = root.join("herdr");
        write(
            &exe,
            r#"#!/bin/sh
exec /bin/cat "$HOME/$1"
"#,
        );
        mode(&exe, 0o700);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
        cmd.env_clear()
            .env("HOME", root)
            .env("PATH", root)
            .args(["watch", "focus", "--scan", "--state-dir"])
            .arg(root);
        let s = Self { tmp, cmd };
        s.rows(&json!([]), &json!([lead("a", "Agent::Tooling")]));
        s
    }
    fn path(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }
    fn status(&self, name: &str) -> PathBuf {
        self.path(&format!(".claude/coordinator/status/Architect::{name}.md"))
    }
    fn rows(&self, spaces: &Value, panes: &Value) {
        write(
            self.path("workspace"),
            json!({"result":{"workspaces":spaces}}).to_string(),
        );
        write(
            self.path("pane"),
            json!({"result":{"panes":panes}}).to_string(),
        );
    }
    fn check(&mut self, expected: &str) {
        let out = self.cmd.output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(text.contains(expected), "expected {expected} in {text}");
    }
}
fn lead(id: &str, name: &str) -> Value {
    json!({"workspace_id":id,"terminal_title_stripped":format!("Architect::{name}"),"tokens":{"role":"architect"},"agent_status":"idle"})
}

#[test]
fn focus_title_fallback() {
    let mut s = Scan::new();
    let mut pane = lead("a", "Agent::Tooling");
    pane["terminal_title_stripped"] = json!("Claude Code");
    s.rows(
        &json!([{"workspace_id":"a","label":"Agent::Tooling"}]),
        &json!([pane]),
    );
    write(s.status("Agent::Tooling"), WAIT);
    s.check(BUSY);
    s.cmd.env("ORCH_ARCHITECT_NAME_FORMAT", ">>{name}");
    s.check(IDLE);
}

#[test]
fn slots() {
    let mut s = Scan::new();
    write(s.status("Agent::Tooling"), WAIT);
    s.cmd.env("ORCH_HEAVY_SLOTS_DIR", "");
    s.check(&format!("slots=0 {IDLE}"));
    let dir = s.path(".claude/heavy-slots");
    let path = dir.join("agenttooling-capture");
    let pid = std::process::id().to_string();
    write(&path, &pid);
    s.check(&format!("slots=1 {BUSY}"));
    mode(&path, 0);
    s.check(&format!("slots=? {IDLE}"));
    mode(&path, 0o600);
    write(&path, "9999999999999999999999");
    s.check(IDLE);
    let mut child = Command::new("/usr/bin/true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    write(&path, dead.to_string());
    s.check(&format!("slots=0 {IDLE}"));
    write(dir.join("other-slot"), pid);
    s.check(&format!("slots=1 {IDLE}"));
    s.cmd.env("ORCH_HEAVY_SLOTS_DIR", &path);
    s.check("slots=?");
}

#[test]
fn status() {
    let mut s = Scan::new();
    s.check(BUSY);
    let path = s.status("Agent::Tooling");
    let other = s.status("Other");
    write(&other, WAIT);
    s.check(BUSY);
    write(&path, "## Waits on the user\n## Next\n- later");
    s.check(BUSY);
    write(&path, format!("{WAIT}Paused: holiday\n"));
    s.check(BUSY);
    write(&path, format!("{WAIT}```\nPaused: example\n```\n"));
    s.check(IDLE);
    for file in [&path, &other] {
        mode(file, 0);
        s.check(&format!("FOCUS READFAIL status {}", file.display()));
        mode(file, 0o600);
    }
    let dir = s.path("locked");
    fs::create_dir_all(dir.join("status")).unwrap();
    mode(&dir, 0);
    s.cmd.env("ORCH_USER_TODO_STATUS_DIR", dir.join("status"));
    s.check(&format!("FOCUS READFAIL status {}/status", dir.display()));
    mode(&dir, 0o700);
}

#[test]
fn executables() {
    let mut s = Scan::new();
    write(s.status("Agent::Tooling"), WAIT);
    let file = s.path("config.toml");
    s.cmd.env("ORCH_CONFIG", &file);
    write(&file, "[herdr]\nbin=''\n");
    s.check(IDLE);
    let bin = s.path("configured");
    fs::rename(s.path("herdr"), &bin).unwrap();
    write(&file, format!("[herdr]\nbin='{}'\n", bin.display()));
    s.check(IDLE);
    write(&bin, "#!/bin/sh\nexit 1\n");
    s.check("FOCUS READFAIL open work:");
}
#[path = "focus/work.rs"]
mod work;

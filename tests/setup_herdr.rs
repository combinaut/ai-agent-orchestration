//! Isolated setup against the pinned Herdr server.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[path = "support/herdr_claude.rs"]
mod herdr_claude;
#[path = "support/herdr_popups.rs"]
mod herdr_popups;
#[path = "support/herdr_selfcheck.rs"]
mod herdr_selfcheck;
#[path = "support/herdr_start.rs"]
mod herdr_start;
#[path = "support/herdr_wizard.rs"]
mod herdr_wizard;
#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/setup_tree.rs"]
mod setup_tree;
struct Server<'a> {
    root: &'a Path,
    child: Child,
    _state: tempfile::TempDir,
}
fn command(root: &Path, name: &str) -> Command {
    let config = root.join(".config/herdr");
    let mut cmd = Command::new(root.join("bin").join(name));
    cmd.current_dir(root)
        .env_clear()
        .env("HOME", root)
        .env("CLAUDE_CONFIG_DIR", root.join(".claude"))
        .env("USER", "tester")
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
        .env("XDG_CONFIG_HOME", root.join(".config"))
        .env("HERDR_CONFIG_PATH", config.join("config.toml"))
        .env("HERDR_SOCKET_PATH", config.join("herdr.sock"))
        .env("ORCH_HOME", root.join(".orch"))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env("ORCH_REPO_URL", setup_fixture::origin(root))
        .env("CI", "true")
        .stdin(Stdio::null());
    cmd
}
#[track_caller]
fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(Instant::now() < deadline, "Herdr did not become ready");
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl<'a> Server<'a> {
    fn start(root: &'a Path) -> Self {
        let state = tempfile::tempdir().unwrap();
        let child = command(root, "herdr")
            .env("XDG_STATE_HOME", state.path())
            .arg("server")
            .spawn()
            .unwrap();
        let mut server = Self {
            root,
            child,
            _state: state,
        };
        until(|| {
            assert!(server.child.try_wait().unwrap().is_none());
            command(root, "herdr")
                .args(["workspace", "list"])
                .output()
                .unwrap()
                .status
                .success()
        });
        server
    }
}

impl Drop for Server<'_> {
    fn drop(&mut self) {
        let _ = command(self.root, "herdr")
            .args(["server", "stop"])
            .output();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn run(root: &Path, program: &str, args: &[&str]) -> String {
    let out = command(root, program).args(args).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success() && !text.contains("REFUSED"), "{text}");
    text
}

fn prepare(root: &Path) {
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    fs::create_dir_all(root.join(".config/herdr")).unwrap();
    let config = root.join(".config/herdr/config.toml");
    fs::write(config, "onboarding = false\n").unwrap();
    setup_fixture::create(root);
    let orch = env::var_os("ORCH_E2E_BINARY").unwrap_or_else(|| env!("CARGO_BIN_EXE_orch").into());
    fs::copy(orch, bin.join("orch")).unwrap();
    symlink(env::var_os("ORCH_E2E_HERDR").unwrap(), bin.join("herdr")).unwrap();
    assert_eq!(run(root, "herdr", &["--version"]).trim(), "herdr 0.9.5");
}

fn order(root: &Path) -> PathBuf {
    let socket = root.join(".config/herdr/herdr.sock");
    let digest = Sha256::digest(socket.as_os_str().as_encoded_bytes());
    root.join(".orch/state/sidebar")
        .join(format!("agent-order-{}", hex::encode(&digest[..8])))
}

fn fail_start(root: &Path) {
    let path = order(root).with_extension("start");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let lock = fs::File::create(path).unwrap();
    lock.try_lock().unwrap();
    let text = run(root, "orch", &["setup"]);
    assert!(
        text.contains("Sidebar starts the next time Herdr starts"),
        "{text}"
    );
    assert!(root.join(".orch/setup/journal/pending-sidebar").exists());
}

fn assert_plugin_start(root: &Path) {
    let plugins = run(root, "herdr", &["plugin", "list", "--json"]);
    let data: Value = serde_json::from_str(&plugins).unwrap();
    assert!(
        data["result"]["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["plugin_id"] == "combinaut.agents"
                && p["enabled"] == true
                && p["source"]["kind"] == "local"),
        "{plugins}"
    );
    let logs = run(
        root,
        "herdr",
        &["plugin", "log", "list", "--plugin", "combinaut.agents"],
    );
    let data: Value = serde_json::from_str(&logs).unwrap();
    assert!(
        data["result"]["logs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["action_id"] == "start" && l["status"] == "succeeded"),
        "{logs}"
    );
}

fn installed(root: &Path) {
    assert_plugin_start(root);
    assert!(!root.join(".orch/setup/journal/pending-sidebar").exists());
    assert!(order(root).with_extension("json").is_file());
    let renderer = order(root).with_extension("renderer");
    fs::write(&renderer, "").unwrap();
    let lease = fs::File::open(renderer).unwrap();
    until(|| lease.try_lock().is_ok());
}

#[test]
#[ignore = "requires the checksum-verified Herdr release"]
fn live_setup_and_retry() {
    for interrupt in [false, true] {
        let home = setup_fixture::Home::new();
        let root = home.path();
        prepare(root);
        let _server = Server::start(root);
        if interrupt {
            fail_start(root);
        } else {
            herdr_wizard::click_answer(root);
        }
        run(root, "orch", &["setup"]);
        if !interrupt {
            herdr_wizard::repeat(root);
            herdr_popups::check(root);
        }
        installed(root);
    }
}

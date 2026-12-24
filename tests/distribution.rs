//! Exercises the documented bootstrap with isolated release assets.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Command, Output},
};
use tempfile::TempDir;
const SCRIPT: &str = include_str!("../get.sh");
const INSTALL: &str = "curl -fsSL https://orch.combinaut.com/install | bash";
const FALLBACK: &str = r#"/bin/bash -c "$(curl -qfsSL https://raw.githubusercontent.com/combinaut/ai-agent-orchestration/main/get.sh)""#;
const CURL: &str = r#"#!/bin/sh
for arg do
  case "$arg" in
    https://orch.combinaut.com/install|*/get.sh)
      case "$CASE" in
        short) sed '$d' "$HOME/get.sh"; exit 0;;
        prefix) sed '$d' "$HOME/get.sh"; exit 1;;
        fail) sed '$s/}$//' "$HOME/get.sh"; echo 'cut off' >&2; exit 1;;
        empty) exit 0;;
      esac
      cat "$HOME/get.sh"; exit;;
  esac
done
while [ "$1" != -o ]; do shift; done
case "$3" in
  *.sha256) shasum -a 256 "$HOME/release" > "$2";;
  */orch-*) cp "$HOME/release" "$2";;
  *) exit 1;;
esac
case "$CASE" in
  asset) exit 1;;
  mismatch) echo bad >> "$2";;
esac
"#;

struct Home(TempDir);
impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("get.sh"), SCRIPT).unwrap();
        fs::write(
            root.join("release"),
            r#"#!/bin/sh
touch "$HOME/called"
"#,
        )
        .unwrap();
        for tool in ["git", "curl"] {
            let file = root.join(tool);
            let body = if tool == "curl" {
                CURL
            } else {
                "#!/bin/sh\ntouch \"$HOME/bad\"\nexit 1"
            };
            fs::write(&file, body).unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::create_dir_all(root.join("env/herdr")).unwrap();
        fs::write(root.join("env/herdr/install.sh"), "touch \"$HOME/bad\"").unwrap();
        Self(dir)
    }
    fn run(&self, command: &str, case: &str, tty: bool) -> Output {
        let mut cmd = if tty {
            terminal(command)
        } else {
            let mut child = Command::new("/bin/bash");
            child.args(["-c", command]);
            child
        };
        let root = self.0.path();
        let out = cmd
            .env_clear()
            .current_dir(root)
            .env("HOME", root)
            .env("CASE", case)
            .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
            .output()
            .unwrap();
        assert!(!root.join("bad").exists(), "{out:?}");
        out
    }
    fn success(&self, command: &str, tty: bool) -> String {
        let out = self.run(command, "ok", tty);
        assert!(out.status.success(), "{out:?}");
        let root = self.0.path();
        let binary = root.join(".local/bin/orch");
        assert_eq!(
            fs::read(&binary).unwrap(),
            fs::read(root.join("release")).unwrap()
        );
        assert_ne!(
            fs::metadata(binary).unwrap().permissions().mode() & 0o100,
            0
        );
        assert!(!root.join("called").exists());
        let message = String::from_utf8(out.stdout).unwrap();
        assert_eq!(message.lines().last(), Some("Run orch setup"));
        message
    }
}
fn terminal(command: &str) -> Command {
    let mut child = Command::new("script");
    if cfg!(target_os = "macos") {
        child.args(["-q", "/dev/null", "/bin/bash", "-c", command]);
    } else {
        child.args(["-qec", command, "/dev/null"]);
    }
    child
}
#[test]
fn documented_download() {
    assert_eq!(SCRIPT.lines().nth(1).unwrap(), format!("# {FALLBACK}"));
    let readme = include_str!("../README.md");
    let guide = include_str!("../docs/installer.md");
    let line = readme
        .lines()
        .find(|row| matches!(*row, INSTALL | FALLBACK))
        .unwrap();
    assert!(guide.lines().any(|row| row == line));
    assert!(guide.lines().any(|row| row == FALLBACK));
    Home::new().success(FALLBACK, false);
    let message = Home::new().success(INSTALL, true);
    assert!(message.contains(r#"export PATH="$HOME/.local/bin:$PATH""#));
    Home::new().success(&format!("{{ {INSTALL}; }} <&-"), false);
    Home::new().success(&format!("echo redirected | {INSTALL}"), false);
}
#[test]
fn piped_installer_leaves_following_input_for_bash() {
    let home = Home::new();
    let out = home.run("{ cat get.sh; echo 'echo ready'; } | bash", "ok", false);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout.ends_with(b"Run orch setup\nready\n"));
}
#[test]
fn path_hint_is_omitted_when_orch_is_on_path() {
    let message = Home::new().success(r#"PATH="$HOME/.local/bin:$PATH" bash get.sh"#, false);
    assert!(!message.contains("export PATH"));
}
#[test]
fn incomplete_downloads_do_not_install() {
    let home = Home::new();
    for case in ["fail", "empty", "prefix", "short"] {
        let out = home.run(INSTALL, case, false);
        assert!(!home.0.path().join(".local").exists(), "{case} {out:?}");
        if case == "fail" {
            assert!(!out.status.success(), "{out:?}");
            assert!(String::from_utf8_lossy(&out.stderr).contains("cut off"));
        }
        assert!(!home.0.path().join("called").exists());
    }
}
#[test]
fn invalid_release_assets_do_not_install() {
    for case in ["asset", "mismatch"] {
        let home = Home::new();
        let out = home.run(INSTALL, case, false);
        assert!(!out.status.success(), "{case} {out:?}");
        assert!(!home.0.path().join(".local/bin/orch").exists());
        assert!(!home.0.path().join("called").exists());
    }
}
#[test]
fn truncated_invocation() {
    let home = Home::new();
    let script = SCRIPT.trim_end();
    let start = script.rfind('\n').unwrap() + 1;
    for cut in start..script.len() {
        fs::write(home.0.path().join("partial"), &script[..cut]).unwrap();
        home.run("cat partial | bash", "ok", false);
        assert!(!home.0.path().join(".local").exists(), "cut at {cut}");
    }
}
#[test]
fn scripts_and_pipes_only_install_the_binary() {
    for cmd in [
        "echo redirected | bash get.sh --env herdr",
        r#"echo redirected | bash -c "$(cat get.sh)" _ --env herdr"#,
        "bash <(cat get.sh)",
        "cat get.sh | bash -s",
    ] {
        Home::new().success(cmd, false);
    }
    Home::new().success("cat get.sh | /bin/bash -s", true);
}

#[test]
fn preserves_existing_file_at_install_path() {
    let home = Home::new();
    let bin = home.0.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let original = b"#!/bin/sh\necho user-tool\n";
    fs::write(bin.join("orch"), original).unwrap();
    home.success("bash get.sh", false);
    assert_eq!(fs::read(bin.join("orch.previous")).unwrap(), original);
    home.success("bash get.sh", false);
    assert_eq!(fs::read(bin.join("orch.previous")).unwrap(), original);
    assert!(bin.join("orch.previous.1").is_file());
}

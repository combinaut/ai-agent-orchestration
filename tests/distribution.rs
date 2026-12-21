//! Exercises the documented bootstrap with isolated release assets.
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Command, Output},
};
use tempfile::TempDir;
const SCRIPT: &str = include_str!("../get.sh");
const CURL: &str = r#"#!/bin/sh
for arg do
  case "$arg" in
    */get.sh)
      case "$CASE" in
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
echo "$*" > "$HOME/called"
if test -t 0; then echo tty
elif ( : 3<&0 ) 2>/dev/null; then cat
else echo closed
fi > "$HOME/input"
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
    fn success(&self, command: &str, tty: bool, stdin: &str, args: &str) {
        let out = self.run(command, "ok", tty);
        assert!(out.status.success(), "{out:?}");
        let root = self.0.path();
        assert_eq!(
            fs::read(root.join(".local/bin/orch")).unwrap(),
            fs::read(root.join("release")).unwrap()
        );
        assert_eq!(
            fs::read_to_string(root.join("called")).unwrap().trim(),
            args
        );
        assert_eq!(
            fs::read_to_string(root.join("input")).unwrap().trim(),
            stdin,
            "{out:?}"
        );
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
fn install_line() -> &'static str {
    SCRIPT.lines().nth(1).unwrap().strip_prefix("# ").unwrap()
}
#[test]
fn documented_download() {
    let line = install_line();
    for doc in [
        include_str!("../README.md"),
        include_str!("../docs/installer.md"),
    ] {
        assert!(doc.lines().any(|row| row == line));
    }
    Home::new().success(line, true, "tty", "setup");
    Home::new().success(&format!("{line} <&-"), false, "closed", "setup");
    Home::new().success(
        &format!("echo redirected | {line}"),
        false,
        "redirected",
        "setup",
    );
}
#[test]
fn incomplete_downloads_do_not_install() {
    let home = Home::new();
    for case in ["fail", "empty", "prefix", "asset", "mismatch"] {
        let out = home.run(install_line(), case, false);
        if matches!(case, "empty" | "prefix") {
            assert!(!home.0.path().join(".local").exists());
        } else {
            assert!(!out.status.success(), "{case} {out:?}");
        }
        if case == "fail" {
            assert!(String::from_utf8_lossy(&out.stderr).contains("cut off"));
        }
        assert!(!home.0.path().join(".local/bin/orch").exists());
        assert!(!home.0.path().join("called").exists());
    }
}
#[test]
fn truncated_invocation() {
    let home = Home::new();
    for suffix in ["", "{ main \"$@\";"] {
        fs::write(
            home.0.path().join("partial"),
            format!("{}{suffix}", SCRIPT.split("{ main").next().unwrap()),
        )
        .unwrap();
        home.run("cat partial | bash", "ok", false);
        assert!(!home.0.path().join(".local").exists());
    }
}
#[test]
fn stdin_and_arguments() {
    let args = "setup --env herdr";
    for cmd in [
        "echo redirected | bash get.sh --env herdr",
        r#"echo redirected | bash -c "$(cat get.sh)" _ --env herdr"#,
    ] {
        Home::new().success(cmd, true, "redirected", args);
    }
    Home::new().success("bash <(cat get.sh) --env herdr", false, "", args);
    Home::new().success("cat get.sh | bash -s -- --env herdr", false, "", args);
    for shell in ["/bin/bash", "bash"] {
        Home::new().success(
            &format!("cat get.sh | {shell} -s -- --env herdr"),
            true,
            "tty",
            args,
        );
    }
}

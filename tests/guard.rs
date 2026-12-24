//! Live comparisons with the installed hook protocol.

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use subprocess::{Capture, Exec, Redirection};

#[path = "guard/repositories.rs"]
mod repositories;
#[path = "guard/scripts.rs"]
mod scripts;

struct Home {
    root: PathBuf,
    big_repo: Option<&'static str>,
    expected: std::cell::RefCell<std::str::Lines<'static>>,
}
impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}
impl Home {
    fn new() -> Self {
        let dir = Command::new("mktemp")
            .args(["-d", "-t", "orch-guard.XXXXXXXX"])
            .output()
            .unwrap();
        assert!(dir.status.success());
        let root = fs::canonicalize(String::from_utf8(dir.stdout).unwrap().trim()).unwrap();
        fs::create_dir_all(root.join(".claude/hooks")).unwrap();
        Self {
            root,
            big_repo: None,
            expected: std::cell::RefCell::new(include_str!("guard/live.jsonl").lines()),
        }
    }
    fn invoke(&self, command: Exec, data: &str) -> Capture {
        let command = match self.big_repo {
            Some(value) => command.env("ORCH_BIG_REPO", value),
            None => command.env_remove("ORCH_BIG_REPO"),
        };
        let mut job = command
            .env("HOME", &self.root)
            .env("TMPDIR", &self.root)
            .env("ORCH_ENV", "none")
            .env_remove("ORCH_CONFIG")
            .stdin(data.to_owned())
            .stdout(Redirection::Pipe)
            .stderr(Redirection::Pipe)
            .start()
            .unwrap();
        let timeout = Duration::from_secs(10);
        let (stdout, stderr) = job
            .communicate()
            .unwrap()
            .limit_time(timeout)
            .read()
            .unwrap();
        let exit_status = job.wait_timeout(timeout).unwrap().unwrap();
        Capture {
            stdout,
            stderr,
            exit_status,
        }
    }
    fn compare(&self, data: &str, mode: Mode) {
        let flags: &[&str] = match mode {
            Mode::Agy => &["--agy"],
            Mode::Strict => &["--strict-errors"],
            _ => &[],
        };
        let rust = Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("guard")
            .args(flags.iter().copied());
        let row = self.expected.borrow_mut().next().unwrap();
        let (status, stdout, stderr): (u32, String, String) = serde_json::from_str(row).unwrap();
        let actual = self.invoke(rust, data);
        if matches!(mode, Mode::MalformedEvent | Mode::UnreadableScript) {
            assert_eq!(status, 0);
            approved_denial(&actual);
            return;
        }
        assert_eq!(actual.exit_status.code(), Some(status), "{data:.120}");
        let normalize = |s: String| s.replace(self.root.to_str().unwrap(), "/fixture");
        assert_eq!(normalize(actual.stderr_str()), stderr);
        let output = normalize(actual.stdout_str());
        if mode == Mode::Agy {
            let parse = |s: &str| serde_json::from_str::<Value>(s).unwrap();
            assert_eq!(parse(&output), parse(&stdout));
        } else {
            assert_eq!(output, stdout);
        }
    }
    fn check(&self, cwd: &Path, command: &str) {
        self.compare(
            &json!({"cwd":cwd,"tool_input":{"command":command}}).to_string(),
            Mode::Bash,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Bash,
    Strict,
    Agy,
    MalformedEvent,
    UnreadableScript,
}

#[test]
fn live_guard_contracts() {
    let mut home = Home::new();
    let repo = home.root.join("repo");
    repositories::repositories(&mut home, &repo);
    events(&home, &repo);
    scripts::compare(&home);
    assert!(home.expected.borrow_mut().next().is_none());
}

fn events(home: &Home, repo: &Path) {
    let input = json!({"command":"git push origin main"});
    for data in [
        "{".into(),
        "{}".into(),
        json!({"cwd":123,"tool_input":input}).to_string(),
        json!({"tool_input":input}).to_string(),
    ] {
        home.compare(&data, Mode::MalformedEvent);
    }
    home.compare(
        &json!({"tool_name":"Read","cwd":repo,"tool_input":input}).to_string(),
        Mode::Bash,
    );
    home.check(repo, "git commit -m \"unterminated");
    home.compare("{}", Mode::Strict);
    home.compare("{", Mode::Agy);
    commands(home, repo);
}

fn commands(home: &Home, repo: &Path) {
    for cmd in [
        "echo feature | xargs git push origin",
        "echo hello | bash",
        "echo git push origin main | bash script.sh",
        "echo git push origin main | sh -c true",
        "git status",
        "git push origin main",
        "echo 'hello",
        "echo \"Fix: dev_2, v1.0-rc",
        "echo \"path/to/file",
        "git commit -m \"fix src/guard",
        "echo 'a=b",
        "echo \"100%",
        "echo \"a+b",
        "echo 'user@host",
        "printf '%s",
        "cat <<EOF > notes.md\nsee src/main.rs",
        "cat <<EOF\nHello world",
        "cat <<'EOF'\nCafé",
    ] {
        home.check(repo, cmd);
        let call = json!({"name":"run_command","args":{"CommandLine":cmd}});
        home.compare(&json!({"toolCall":call,"cwd":repo}).to_string(), Mode::Agy);
    }
}

fn approved_denial(actual: &Capture) {
    assert_eq!(actual.exit_status.code(), Some(2));
    assert_ne!(actual.stderr_str(), "");
    assert_eq!(actual.stdout_str(), "");
}

fn guard(home: &Home, cwd: &Path, command: &str) -> Capture {
    let event = json!({"cwd":cwd,"tool_input":{"command":command}});
    home.invoke(
        Exec::cmd(env!("CARGO_BIN_EXE_orch")).arg("guard"),
        &event.to_string(),
    )
}

#[path = "guard/regressions.rs"]
mod regressions;

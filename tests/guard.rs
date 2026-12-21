//! Live comparisons with the installed hook protocol.

use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};
use subprocess::{Capture, Exec, Redirection};

#[path = "guard/record.rs"]
mod record;
#[path = "guard/repositories.rs"]
mod repositories;
#[path = "guard/scripts.rs"]
mod scripts;

struct Home {
    root: PathBuf,
    big_repo: Option<&'static str>,
    python: PathBuf,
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
        let python = Command::new("python3")
            .args(["-I", "-S", "-c", "import sys; print(sys.executable)"])
            .output()
            .unwrap();
        assert!(python.status.success());
        let python = PathBuf::from(String::from_utf8(python.stdout).unwrap().trim());
        Self {
            root,
            big_repo: None,
            python,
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
        let (hook, flags): (_, &[&str]) = match mode {
            Mode::Agy => ("hooks/guard-bash-agy.py", &["--agy"]),
            Mode::Strict => ("hooks/guard-bash.py", &["--strict-errors"]),
            _ => ("hooks/guard-bash.py", &[]),
        };
        let mut reference = Exec::cmd(&self.python).arg(hook);
        if mode == Mode::Strict {
            reference = reference.args(flags.iter().copied());
        }
        let rust = Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("guard")
            .args(flags.iter().copied());
        let expected = self.invoke(reference, data);
        let actual = self.invoke(rust, data);
        compare_output(mode, data, expected, actual);
    }
    fn check(&self, cwd: &Path, command: &str) {
        self.compare(
            &json!({"cwd":cwd,"tool_input":{"command":command}}).to_string(),
            Mode::Bash,
        );
    }
}
fn compare_output(mode: Mode, data: &str, expected: Capture, actual: Capture) {
    if matches!(mode, Mode::MalformedEvent | Mode::UnreadableScript) {
        approved_denial(&expected, &actual);
        return;
    }
    assert_eq!(
        actual.exit_status.code(),
        expected.exit_status.code(),
        "{:.250} {} expected stderr {}",
        data,
        actual.stderr_str(),
        expected.stderr_str()
    );
    assert_eq!(actual.stderr_str(), expected.stderr_str(), "{data:.120}");
    if mode == Mode::Agy {
        let response = |out: Capture| serde_json::from_slice::<Value>(&out.stdout).unwrap();
        assert_eq!(response(actual), response(expected));
    } else {
        assert_eq!(actual.stdout, expected.stdout);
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

fn approved_denial(expected: &Capture, actual: &Capture) {
    assert!(expected.success());
    assert_eq!(actual.exit_status.code(), Some(2));
    assert_ne!(actual.stderr_str(), "");
    assert_eq!(actual.stdout_str(), "");
}

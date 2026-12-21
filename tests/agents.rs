//! Temporary-home interoperability checks and fake Herdr.
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fake() -> Result {
    if let Some(mark) = env::var_os("HERDR_MARK") {
        use std::io::Write;
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(mark)?;
        writeln!(log, "{}", env::args().skip(1).collect::<Vec<_>>().join(" "))?;
    }
    restricted::check_environment()?;
    let args: Vec<_> = env::args().skip(1).collect();
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["workspace", "list"] => {
            json!({"workspaces":[{"workspace_id":"w","tokens":{"owner":"a"}},{"workspace_id":"a"}]})
        }
        ["pane", "list"] => {
            json!({"panes":[{"pane_id":"p","workspace_id":"w","agent":"codex"},{"pane_id":"q","workspace_id":"a"}]})
        }
        ["pane", "process-info", "--pane", pane] => {
            let pid = signal::foreground(pane)?;
            json!({"process_info":{"shell_pid":99_999_999,"pane_id":pane,"foreground_processes":[{"pid":pid}]}})
        }
        ["pane", "get", _] => {
            json!({"pane":{"cwd":env::var("PANE_DIR").or_else(|_|env::var("HOME"))?}})
        }
        ["agent", "start", ..] => {
            cases::trust_at_start(&words)?;
            if env::var_os("ARGV").is_some() {
                println!("{}", json!(args));
            } else {
                println!("{}", args.join(" "));
            }
            return Ok(());
        }
        _ => close::fake(&words)?,
    };
    println!("{}", json!({"result":result}));
    Ok(())
}

fn cli(home: &Path, old: bool, caller: &str) -> Result<Command> {
    use std::os::unix::process::CommandExt;
    let mut c = Command::new(env!("CARGO_BIN_EXE_orch"));
    if old {
        c.arg0("orch-signal");
    } else {
        c.arg("signal");
    }
    c.env_clear()
        .env("PATH", env::var_os("PATH").ok_or("no PATH")?)
        .env("HOME", home)
        .env("HERDR_BIN_PATH", env::current_exe()?)
        .env("HERDR_PANE_ID", caller)
        .env("CALLER", caller)
        .env("ORCH_ENV", "herdr");
    Ok(c)
}
fn ok(out: Output) -> Result<String> {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}
fn files(home: &Path) -> PathBuf {
    home.join(".claude/coordinator/worker-signals")
}
fn record(dir: &Path, prefix: &str) -> Result<Value> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(path) = find(dir, prefix) {
            return Ok(serde_json::from_slice(&fs::read(path)?)?);
        }
        std::thread::yield_now();
    }
    Err("record missing".into())
}
fn find(dir: &Path, prefix: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .find(|p| {
            p.file_name().to_string_lossy().starts_with(prefix)
                && p.path().extension().is_some_and(|e| e == "json")
        })
        .map(|p| p.path())
}
fn completion(home: &Path) -> Result {
    let dir = files(home);
    ok(cli(home, true, "p")?
        .args(["heartbeat", "--new-job"])
        .output()?)?;
    let first = record(&dir, "pane-")?;
    let mut args = [
        "done",
        "--outcome",
        "succeeded",
        "--report",
        "/report",
        "--summary",
        "passed",
    ];
    ok(cli(home, false, "p")?.args(args).output()?)?;
    let done = record(&dir, "pane-")?;
    assert_eq!(first["job"], done["job"]);
    assert_eq!(done["done_events"][0]["summary"], "passed");
    for old in [true, false] {
        let duplicate = cli(home, old, "p")?.args(args).output()?;
        assert_eq!(
            String::from_utf8(duplicate.stderr)?.trim(),
            "orch-signal: done unchanged; no new completion"
        );
        assert_eq!(record(&dir, "pane-")?, done);
    }
    args[2] = "failed";
    ok(cli(home, false, "p")?.args(args).output()?)?;
    assert_eq!(
        record(&dir, "pane-")?["done_events"][1]["outcome"],
        "failed"
    );
    Ok(())
}

fn exchange(home: &Path, old: bool) -> Result {
    let child = cli(home, old, "p")?
        .args(["ask", "--question", "which?", "--timeout", "8"])
        .stdout(Stdio::piped())
        .spawn()?;
    let dir = files(home);
    let v = record(&dir, "signal-")?;
    let id = v["id"].as_str().ok_or("missing id")?;
    for legacy in [true, false] {
        let line = ok(cli(home, legacy, "q")?.arg("list").output()?)?;
        assert_eq!(
            line,
            format!("WORKER QUESTION p owner=a id={id} workspace=w question=which? options=\n")
        );
    }
    assert_eq!(
        cli(home, false, "p")?
            .args(["answer", id, "no"])
            .output()?
            .status
            .code(),
        Some(1)
    );
    ok(cli(home, !old, "q")?.args(["answer", id, "yes"]).output()?)?;
    assert_eq!(ok(child.wait_with_output()?)?, "yes\n");
    let receipt = record(&dir, "signal-")?;
    assert_eq!(receipt["cleanup"], true);
    assert_eq!(receipt["resume_answer"], "yes");
    Ok(())
}
#[path = "agents/cases.rs"]
mod cases;
#[path = "agents/close.rs"]
mod close;
#[path = "agents/recycle.rs"]
mod recycle;
#[path = "agents/restricted.rs"]
mod restricted;
#[path = "agents/signal.rs"]
mod signal;
#[path = "agents/start.rs"]
mod start;
fn main() -> Result {
    if env::var_os("CALLER").is_some()
        || env::args()
            .next()
            .is_some_and(|a| a.ends_with("/fake-herdr"))
    {
        return fake();
    }
    let started = Instant::now();
    cases::run()?;
    eprintln!("agent cases {:?}", started.elapsed());
    let tmp = tempfile::tempdir()?;
    completion(tmp.path())?;
    signal::checks()?;
    start::checks()?;
    close::checks()?;
    recycle::check()?;
    for old in [false, true] {
        exchange(tempfile::tempdir()?.path(), old)?;
    }
    Ok(())
}

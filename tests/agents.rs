//! Temporary-home interoperability checks and fake Herdr.
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[path = "agents/herdr.rs"]
mod herdr;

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
    let args = [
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
#[path = "agents/architect.rs"]
mod architect;
#[path = "agents/cases.rs"]
mod cases;
#[path = "agents/close.rs"]
mod close;
#[path = "agents/coordinator.rs"]
mod coordinator;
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
        return herdr::fake();
    }
    if env::args().any(|a| a == "--list") {
        if !env::args().any(|a| a == "--ignored") {
            println!("main: test");
        }
        return Ok(());
    }
    if env::args().any(|arg| arg == "--coordinator") {
        return coordinator::checks();
    }
    coordinator::checks()?;
    architect::checks()?;
    cases::run()?;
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

fn save_consent(home: &std::path::Path) -> Result {
    let cache = home.join(".gemini/antigravity-cli/cache");
    fs::create_dir_all(&cache)?;
    fs::write(
        cache.join("onboarding.json"),
        r#"{"onboardingComplete":true}"#,
    )?;
    Ok(())
}

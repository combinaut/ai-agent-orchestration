use super::super::{cli, files, find, record};
use super::{Command, Path, Result, env, fs, ok, refused, symlink};
use std::os::unix::fs::PermissionsExt;

const ASK: &[&str] = &["ask", "--question", "which", "--timeout", "4"];
const HEART: &[&str] = &["heartbeat", "--new-job"];
const DONE: &[&str] = &[
    "done",
    "--outcome",
    "succeeded",
    "--report",
    "/r",
    "--summary",
    "passed",
];
const ID: &str = "signal-00000000000000000000000000000000";
const ANSWER: &[&str] = &["answer", ID, "yes"];

fn mode(path: &Path, bits: u32) -> Result {
    fs::set_permissions(path, fs::Permissions::from_mode(bits))?;
    Ok(())
}

pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let root = home.join("locked");
    fs::create_dir(&root)?;
    mode(&root, 0o555)?;
    for args in [ASK, &["list"], HEART, DONE, ANSWER] {
        denied(home, args, &root, &root)?;
    }
    for path in ["locked", "locked/questions", "locked/new/questions"] {
        denied(home, &["list"], Path::new(path), Path::new(path))?;
    }
    denied(home, ASK, &root.join("questions"), &root.join("questions"))?;
    mode(&root, 0o700)?;
    for depth in 0..=2 {
        signals(depth)?;
    }
    failures(home)?;
    alias()
}
fn denied(home: &Path, args: &[&str], panel: &Path, target: &Path) -> Result {
    let caller = if args == ANSWER { "q" } else { "p" };
    let out = cli(home, false, caller)?
        .current_dir(home)
        .env("ORCH_USER_QUESTIONS_DIR", panel)
        .args(args)
        .output()?;
    let msg = String::from_utf8(out.stderr)?;
    assert_eq!(out.status.code(), Some(73), "{args:?} {msg}");
    assert_eq!(
        msg,
        format!(
            "orch-signal: cannot write {} (sandbox?); run this command escalated\n",
            target.display()
        )
    );
    Ok(())
}
fn signals(depth: usize) -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let dir = files(home);
    let root = dir.ancestors().nth(depth).ok_or("root")?;
    fs::create_dir_all(root)?;
    if depth == 0 {
        fs::write(
            dir.join(format!("{ID}.json")),
            r#"{"owner":"a","deadline":9999999999,"pane":"other"}"#,
        )?;
    }
    mode(root, 0o555)?;
    let panel = home.join("questions");
    denied(home, HEART, &panel, &dir)?;
    denied(home, DONE, &panel, &dir)?;
    if depth == 0 {
        denied(home, ASK, &panel, &dir)?;
        denied(home, ANSWER, &panel, &dir)?;
    }
    mode(root, 0o700)
}
fn failures(home: &Path) -> Result {
    let dir = files(home);
    refused(
        cli(home, false, "p")?.env("PATH", home).args(HEART),
        1,
        "cannot read caller process ancestry (sandbox?); run this command escalated",
    )?;
    assert!(!dir.exists());
    fs::create_dir_all(dir.parent().ok_or("parent")?)?;
    fs::write(&dir, "")?;
    refused(cli(home, false, "p")?.args(HEART), 1, "orch-signal:")?;
    fs::remove_file(&dir)?;
    ok(cli(home, false, "p")?.args(HEART).output()?)?;
    let path = find(&dir, "pane-").ok_or("record")?;
    mode(&path, 0)?;
    refused(
        cli(home, false, "p")?.args(HEART),
        1,
        &path.display().to_string(),
    )?;
    mode(&path, 0o600)
}
fn alias() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let link = home.join("orch-signal");
    symlink(env!("CARGO_BIN_EXE_orch"), &link)?;
    let config = home.join("config.toml");
    fs::write(
        &config,
        format!(
            "[workers]\nask_timeout_s=1\n[herdr]\nbin='{}'",
            env::current_exe()?.display()
        ),
    )?;
    let call = |args: &[&str]| {
        Command::new(&link)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home)
            .env("CALLER", "p")
            .env("ORCH_CONFIG", &config)
            .args(args)
            .output()
    };
    events(home, call)?;
    let timeout = call(&["ask", "--question", "which"])?;
    assert_eq!(timeout.status.code(), Some(1));
    let message = String::from_utf8(timeout.stderr)?;
    assert_eq!(message.lines().count(), 1);
    assert!(
        message.starts_with("orch-signal: question ") && message.ends_with("timed out after 1s\n"),
        "{message}"
    );
    Ok(())
}
fn events(home: &Path, call: impl Fn(&[&str]) -> std::io::Result<std::process::Output>) -> Result {
    ok(call(HEART)?)?;
    ok(call(DONE)?)?;
    let original = record(&files(home), "pane-")?;
    let dup = call(DONE)?;
    assert!(dup.status.success());
    assert_eq!(
        String::from_utf8(dup.stderr)?,
        "orch-signal: done unchanged; no new completion\norch-signal: report file unavailable: /r\n"
    );
    assert_eq!(record(&files(home), "pane-")?, original);
    let mut changed = DONE.to_vec();
    changed[2] = "failed";
    ok(call(&changed)?)?;
    assert_eq!(
        record(&files(home), "pane-")?["done_events"][1]["outcome"],
        "failed"
    );

    Ok(())
}

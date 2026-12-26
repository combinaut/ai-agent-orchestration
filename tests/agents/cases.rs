use super::{Command, Path, Result, env, fs, ok, start::worker};
use std::os::unix::fs::symlink;
#[path = "cursor.rs"]
mod cursor;
#[path = "denials.rs"]
mod denials;
#[path = "gemini.rs"]
mod gemini;
#[path = "ledger.rs"]
mod ledger;
#[path = "pi.rs"]
mod pi;
pub(super) fn run() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    codex(home)?;
    cursor::check(home)?;
    for provider in ["codex", "cursor", "pi", "gemini"] {
        invalid(home, provider)?;
    }
    ledger::checks()?;
    denials::checks()?;
    gemini::checks()?;
    pi::checks(home)
}

pub(super) fn trust_at_start(words: &[&str]) -> Result {
    if words.get(4) != Some(&"agy") {
        return Ok(());
    }
    let home = std::path::PathBuf::from(env::var_os("HOME").ok_or("home")?);
    let path = home.join(".gemini/antigravity-cli/settings.json");
    let settings: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    assert_eq!(
        settings["trustedWorkspaces"],
        serde_json::json!([home.canonicalize()?])
    );
    Ok(())
}
fn launch(home: &Path, provider: &str, tier: &str) -> Result<Command> {
    let mut cmd = worker(home)?;
    cmd.args([
        "worker",
        "start",
        "--provider",
        provider,
        "fix-login-bug",
        "p",
        tier,
    ]);
    Ok(cmd)
}
fn refused(cmd: &mut Command, code: i32, needle: &str) -> Result {
    check_refusal(cmd, code, needle, "")
}
fn check_refusal(cmd: &mut Command, code: i32, needle: &str, calls: &str) -> Result {
    let dir = tempfile::tempdir()?;
    let mark = dir.path().join("called");
    fs::write(&mark, "")?;
    cmd.env("HERDR_MARK", &mark);
    let out = cmd.output()?;
    cmd.env_remove("HERDR_MARK");
    if cmd.get_args().any(|arg| arg == "pi" || arg == "cursor") {
        assert_eq!(fs::read_to_string(mark)?, calls, "{cmd:?}");
    }
    let message = String::from_utf8(out.stderr)?;
    assert_eq!(out.status.code(), Some(code), "{cmd:?}: {message}");
    assert!(
        message.contains(needle),
        "{cmd:?}: {message} expected {needle}"
    );
    assert_eq!(out.stdout, b"");
    Ok(())
}
fn invalid(home: &Path, provider: &str) -> Result {
    for name in [
        "architect",
        "Architect-x",
        "my-architect",
        "-s",
        "coordinator",
        "W1",
        "bad/name",
        "architect-job",
        "A",
    ] {
        let msg = if name.to_lowercase().contains("architect") {
            "cannot contain 'architect'"
        } else if name == "coordinator" {
            "reserved"
        } else {
            "start with a lowercase letter"
        };
        refused(
            worker(home)?.args([
                "worker",
                "start",
                "--provider",
                provider,
                name,
                "p",
                "worker",
            ]),
            2,
            msg,
        )?;
    }
    enabled(home, provider)
}
fn enabled(home: &Path, provider: &str) -> Result {
    let mut cmd = launch(home, provider, "worker")?;
    refused(
        cmd.env("ORCH_PROVIDERS", "claude"),
        1,
        &format!("{provider} is off; add \"{provider}\" to providers.enabled (ORCH_PROVIDERS)"),
    )?;
    if provider != "codex" {
        refused(
            cmd.env("ORCH_PROVIDERS", ""),
            1,
            &format!("{provider} is not configured"),
        )?;
    }
    Ok(())
}

fn codex(home: &Path) -> Result {
    for (tier, model, key, effort) in [
        ("worker", "worker", "worker", "low"),
        ("smart", "smart", "smart", "high"),
        ("reviewer", "worker", "review", "xhigh"),
        ("smart-reviewer", "smart", "review", "xhigh"),
    ] {
        let mut cmd = launch(home, "codex", tier)?;
        refused(
            &mut cmd,
            1,
            &format!(
                "set models.codex_{model} (ORCH_CODEX_{}_MODEL)",
                model.to_uppercase()
            ),
        )?;
        cmd.env("ORCH_CODEX_SMART_MODEL", "smart")
            .env("ORCH_CODEX_WORKER_MODEL", "worker");
        let expected = format!(
            "agent start fix-login-bug --kind codex --pane p -- --no-daemon --dangerously-bypass-hook-trust --model {model} -c allow_login_shell=false -c model_reasoning_effort="
        );
        let dir = serde_json::json!(home.canonicalize()?);
        let trust = format!(r#" -c projects={{ {dir} = {{ trust_level = "trusted" }} }}"#);
        if tier == model {
            assert_eq!(ok(cmd.output()?)?, format!("{expected}medium{trust}\n"));
        }
        cmd.env(
            format!("ORCH_CODEX_{}_REASONING_EFFORT", key.to_uppercase()),
            effort,
        );
        assert_eq!(ok(cmd.output()?)?, format!("{expected}{effort}{trust}\n"));
    }
    invalid_codex(home)
}
fn invalid_codex(home: &Path) -> Result {
    let mut cmd = launch(home, "codex", "smart")?;
    cmd.env("ORCH_CODEX_SMART_MODEL", "m");
    for bad in ["high xhigh", "-x", "High", ""] {
        refused(
            cmd.env("ORCH_CODEX_SMART_REASONING_EFFORT", bad),
            2,
            "ORCH_CODEX_SMART_REASONING_EFFORT: must be one lowercase word",
        )?;
    }
    refused(
        cmd.env_remove("ORCH_CODEX_SMART_REASONING_EFFORT")
            .args(["-s", "danger-full-access"]),
        2,
        "arguments",
    )?;
    refused(&mut launch(home, "codex", "other")?, 2, "tier")?;
    for pane in ["p;x", "-p2"] {
        refused(
            worker(home)?.args(["worker", "start", "fix", pane, "worker"]),
            2,
            "",
        )?;
    }
    Ok(())
}

pub(super) fn record_call(args: &[String]) -> Result {
    if let Some(mark) = env::var_os("HERDR_MARK") {
        use std::io::Write;
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(mark)?;
        log.write_all(format!("{}\n", args.join(" ")).as_bytes())?;
    }
    Ok(())
}

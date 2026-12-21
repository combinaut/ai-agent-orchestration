use super::{Command, Path, Result, env, fs, ok, start::worker};
use std::os::unix::fs::symlink;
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
    cursor(home)?;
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
    let out = cmd.output()?;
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
        "W1",
        "bad/name",
    ] {
        let msg = if name.to_lowercase().contains("architect") {
            "cannot contain 'architect'"
        } else {
            "bad agent name"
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
        if tier == model {
            assert_eq!(ok(cmd.output()?)?, format!("{expected}medium\n"));
        }
        cmd.env(
            format!("ORCH_CODEX_{}_REASONING_EFFORT", key.to_uppercase()),
            effort,
        );
        assert_eq!(ok(cmd.output()?)?, format!("{expected}{effort}\n"));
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

fn cursor(home: &Path) -> Result {
    for tier in ["worker", "smart"] {
        let mut cmd = launch(home, "cursor", tier)?;
        cmd.env("ORCH_CURSOR_SMART_MODEL", "smart")
            .env("ORCH_PROVIDERS", "");
        let prefix = "agent start fix-login-bug --kind cursor --pane p -- --model";
        assert_eq!(ok(cmd.output()?)?, format!("{prefix} smart --trust\n"));
        cmd.env("ORCH_CURSOR_WORKER_MODEL", "worker");
        assert_eq!(ok(cmd.output()?)?, format!("{prefix} {tier} --trust\n"));
        assert_eq!(
            ok(cmd.arg("--no-trust").output()?)?,
            format!("{prefix} {tier}\n")
        );
    }
    for args in [
        &["--sandbox", "disabled"][..],
        &["--model=x"],
        &["--trust"],
        &["--no-trust", "--model"],
        &["--no-trust", "--trust"],
    ] {
        refused(
            launch(home, "cursor", "worker")?
                .env("ORCH_CURSOR_WORKER_MODEL", "m")
                .args(args),
            2,
            "except --no-trust",
        )?;
    }
    Ok(())
}

//! Startup output contracts.
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    process::{Command, Output},
};
use tempfile::TempDir;

fn command(home: &TempDir, name: &str) -> Command {
    let path = home.path().join(name);
    if !path.exists() {
        symlink(env!("CARGO_BIN_EXE_orch"), &path).unwrap();
    }
    let mut cmd = Command::new(path);
    cmd.env_clear()
        .current_dir(home.path())
        .env("HOME", home.path());
    cmd
}
fn settings(home: &TempDir, text: &str) -> Command {
    fs::write(home.path().join("cfg"), text).unwrap();
    let mut cmd = command(home, "orch-settings");
    cmd.env("ORCH_CONFIG", "cfg");
    cmd
}
fn output(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn rejects(out: &Output, reason: &str) {
    const INPUT_ERROR: i32 = 2;
    assert_eq!(out.status.code(), Some(INPUT_ERROR));
    assert_eq!(out.stdout, b"");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.starts_with("ERROR: ") && error.contains(reason),
        "{error}"
    );
}
fn lines(cmd: &mut Command, expected: &[&str]) {
    let text = output(cmd);
    for line in expected {
        assert!(text.lines().any(|s| s == *line), "{line}: {text}");
    }
}
#[test]
fn defaults() {
    let h = tempfile::tempdir().unwrap();
    let mut cmd = command(&h, "orch-settings");
    let text = output(&mut cmd);
    assert_eq!(
        text.lines().count(),
        include_str!("fixtures/settings/custom.out").lines().count()
            + usize::from(cfg!(feature = "remote"))
    );
    lines(
        &mut cmd,
        &[
            "ORCH_RECYCLE_TOKENS=300000",
            "ORCH_REVIEW_FINALIZE_COMMENT=1",
            "ORCH_REVIEW_ATTRIBUTION_TRAILER=1",
            "ORCH_WORKER_AVOID=",
            "ORCH_WORKER_AVOID_UNTIL=",
            "ORCH_REMOTE_CONTROL_ARCHITECTS=1",
            "ORCH_PROVIDERS=claude,codex",
            "ORCH_CLAUDE_TIERS=haiku,sonnet,opus,fable",
            "ORCH_CODEX_WORKER_MODEL=<codex-worker-model>",
            "ORCH_CODEX_SMART_MODEL=<codex-smart-model>",
        ],
    );
}
#[test]
fn overrides() {
    let h = tempfile::tempdir().unwrap();
    let mut cmd = settings(
        &h,
        "# note\nmodels.architect='file'\nmodels.coordinator='ignored'\nrecycle.park_idle=true\nremote_control.architects=false\npr.author='me'",
    );
    cmd.env("ORCH_COORDINATOR_MODEL", "env");
    lines(
        &mut cmd,
        &[
            "ORCH_ARCHITECT_MODEL=file",
            "ORCH_COORDINATOR_MODEL=env",
            "ORCH_PARK_IDLE=1",
            "ORCH_RECYCLE_TOKENS=300000",
            "ORCH_REMOTE_CONTROL_ARCHITECTS=0",
            "ORCH_PR_AUTHOR=me",
        ],
    );
    let text = output(&mut cmd);
    let format = regex::Regex::new("^ORCH_[A-Z0-9_]+=").unwrap();
    assert!(text.lines().all(|s| format.is_match(s)) && !text.contains("ignored"));
    lines(cmd.env("ORCH_PR_AUTHOR", ""), &["ORCH_PR_AUTHOR="]);
}
#[test]
fn model_tiers() {
    let h = tempfile::tempdir().unwrap();
    lines(
        &mut settings(
            &h,
            "providers.enabled=['claude']\nproviders.claude=['opus','haiku','sonnet']",
        ),
        &[
            "ORCH_PROVIDERS=claude",
            "ORCH_CLAUDE_TIERS=haiku,sonnet,opus",
        ],
    );
    for text in [
        "models.codex_worker='only'\nmodels.codex_smart=''",
        "models.codex_smart='only'",
    ] {
        lines(
            &mut settings(&h, text),
            &[
                "ORCH_CODEX_WORKER_MODEL=only",
                "ORCH_CODEX_SMART_MODEL=only",
            ],
        );
    }
}
#[test]
fn invalid_inputs() {
    let h = tempfile::tempdir().unwrap();
    for (cfg, reason) in [
        (
            "providers.enabled=['codex']",
            "providers.enabled: must include \"claude\"",
        ),
        (
            "providers.claude=[]",
            "providers.claude: must name at least one",
        ),
        (
            "providers.claude=['mini']",
            "providers.claude: unknown entry \"mini\"",
        ),
        ("pr.bogus=1", "pr.bogus: unknown key"),
        (
            r#"pr.author="a\nORCH_ARCHITECT_MODEL=evil""#,
            "ORCH_PR_AUTHOR: the value contains a control character",
        ),
    ] {
        rejects(&settings(&h, cfg).output().unwrap(), reason);
    }
    rejects(
        &command(&h, "orch-settings")
            .env("ORCH_CONFIG", "absent")
            .output()
            .unwrap(),
        "ORCH_CONFIG is not a regular file",
    );
}
#[test]
fn explicit_file() {
    let h = tempfile::tempdir().unwrap();
    fs::write(h.path().join("-x"), "pr.author='explicit'").unwrap();
    for arg in ["--bad", "-x", "absent"] {
        rejects(
            &command(&h, "orch-settings").arg(arg).output().unwrap(),
            "ERROR: ",
        );
    }
    lines(
        command(&h, "orch-settings").arg("./-x"),
        &["ORCH_PR_AUTHOR=explicit"],
    );
}

#[path = "startup/agents.rs"]
mod agents;

use super::{Command, Path, Result, env, fs, launch, ok, refused, symlink};
use serde_json::{Value, json};
const BIN: &str = env!("CARGO_BIN_EXE_orch");
pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path().canonicalize()?.join("a home");
    fs::create_dir_all(home.join(".local/bin"))?;
    let mut cmd = launch(&home, "gemini", "worker")?;
    refused(
        cmd.env("ORCH_PROVIDERS", "claude,gemini")
            .env("ORCH_GEMINI_WORKER_MODEL", "<placeholder>"),
        1,
        "gemini is not configured",
    )?;
    cmd.env("ORCH_GEMINI_WORKER_MODEL", "worker");
    refused(&mut cmd, 2, "report directory")?;
    refused(
        &mut launch(&home, "gemini", "fast")?,
        2,
        "tier must be worker or smart, not 'fast'",
    )?;
    let reports = home.join("reports");
    cmd.arg(&reports);
    refused(
        &mut cmd,
        1,
        "Gemini first-run consent not done: run orch setup",
    )?;
    super::super::save_consent(&home)?;
    installation(&home, &mut cmd)?;
    flags(&home)?;
    pane(&home, &mut cmd)?;
    directories(&home)?;
    links(&home)?;
    Ok(())
}

fn installation(home: &Path, cmd: &mut Command) -> Result {
    let plugin = home.join(".gemini/config/plugins/ai-agent-orchestration");
    fs::create_dir_all(plugin.join("rules"))?;
    refused(cmd, 1, "plugin.json is missing")?;
    fs::write(plugin.join("plugin.json"), "{}")?;
    symlink(home.join("rules"), plugin.join("rules/AGENTS.md"))?;
    refused(cmd, 1, "AGENTS.md is missing")?;
    fs::write(home.join("rules"), "")?;
    refused(cmd, 1, "without the Bash guard")?;
    fs::write(plugin.join("hooks.json"), "{}")?;
    let wrapper = home.join(".local/bin/orch-signal-agy");
    refused(cmd, 1, "orch-signal-agy is missing")?;
    fs::write(&wrapper, "")?;
    refused(cmd, 1, "not executable")?;
    fs::remove_file(&wrapper)?;
    symlink("/bin/sh", &wrapper)?;
    refused(cmd, 1, "does not link")?;
    fs::remove_file(&wrapper)?;
    fs::hard_link(BIN, &wrapper)?;
    refused(cmd, 1, "does not link")?;
    fs::rename(&wrapper, home.join("other"))?;
    symlink("../../other", &wrapper)?;
    refused(cmd, 1, "does not link")?;
    fs::remove_file(&wrapper)?;
    symlink(BIN, &wrapper)?;
    assert!(!home.join(".gemini/antigravity-cli/settings.json").exists());
    Ok(())
}

fn flags(home: &Path) -> Result {
    for flag in [
        "--model",
        "--model=x",
        "--mode",
        "--mode=plan",
        "--dangerously-skip-permissions",
        "--remote-agent",
        "--remote-control",
        "--sandbox",
        "--continue",
        "--conversation",
        "--settings",
        "--unknown",
        "--add-dir",
    ] {
        refused(
            launch(home, "gemini", "worker")?
                .env("ORCH_GEMINI_WORKER_MODEL", "worker")
                .arg(home)
                .arg(flag),
            2,
            "expected --add-dir",
        )?;
    }
    Ok(())
}
fn pane(home: &Path, cmd: &mut Command) -> Result {
    for path in [Path::new("."), &home.join("missing")] {
        refused(
            launch(home, "gemini", "worker")?
                .env("ORCH_GEMINI_WORKER_MODEL", "worker")
                .arg(home)
                .arg("--add-dir")
                .arg(path),
            2,
            "absolute directory",
        )?;
    }
    refused(
        cmd.env("PANE_DIR", "relative"),
        1,
        "pane p has no absolute directory",
    )?;
    refused(
        cmd.env("HERDR_BIN_PATH", "/usr/bin/false"),
        1,
        "cannot read the directory of pane p",
    )?;
    let settings = home.join(".gemini/antigravity-cli");
    fs::create_dir_all(&settings)?;
    fs::write(settings.join("settings.json"), "{")?;
    refused(
        cmd.env("HERDR_BIN_PATH", env::current_exe()?)
            .env("PANE_DIR", home),
        1,
        "settings.json",
    )?;
    fs::remove_file(settings.join("settings.json"))?;
    Ok(())
}

fn directories(home: &Path) -> Result {
    let link = home.join("link");
    symlink(home, &link)?;
    for tier in ["worker", "smart"] {
        let out = launch(home, "gemini", tier)?
            .env("ARGV", "1")
            .env("ORCH_PROVIDERS", "")
            .env("ORCH_GEMINI_SMART_MODEL", "smart")
            .env("ORCH_GEMINI_WORKER_MODEL", "worker")
            .arg(link.join("nested/new reports"))
            .arg("--add-dir")
            .arg(home)
            .arg("--add-dir")
            .arg(home.join(".local"))
            .output()?;
        let args: Value = serde_json::from_str(&ok(out)?)?;
        assert_eq!(args, expected(home, tier));
    }
    assert!(home.join("nested/new reports").is_dir());
    Ok(())
}
fn expected(home: &Path, tier: &str) -> Value {
    json!([
        "agent",
        "start",
        "fix-login-bug",
        "--kind",
        "agy",
        "--pane",
        "p",
        "--",
        "--model",
        tier,
        "--mode",
        "accept-edits",
        "--add-dir",
        home,
        "--add-dir",
        home.join(".local"),
        "--add-dir",
        home.join("nested/new reports")
    ])
}

fn links(home: &Path) -> Result {
    let bin = home.join(".local/bin/orch");
    symlink(BIN, &bin)?;
    let relative = home.join("orch");
    symlink(".local/bin/orch", &relative)?;
    for path in [bin, relative] {
        let out = Command::new(path)
            .env_clear()
            .env("HOME", home)
            .env("CALLER", "p")
            .env("HERDR_BIN_PATH", env::current_exe()?)
            .env("ORCH_GEMINI_SMART_MODEL", "smart")
            .current_dir("/")
            .args([
                "worker",
                "start",
                "--provider",
                "gemini",
                "fix",
                "p",
                "worker",
            ])
            .arg(home)
            .output()?;
        assert!(ok(out)?.contains("--model smart --mode accept-edits"));
    }
    Ok(())
}

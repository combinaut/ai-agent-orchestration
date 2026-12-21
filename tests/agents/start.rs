use super::{Command, Path, Result, env, fs, ok};

pub(super) fn worker(home: &Path) -> Result<Command> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", env::var_os("PATH").ok_or("PATH")?)
        .env("HERDR_BIN_PATH", env::current_exe()?)
        .env("CALLER", "p");
    Ok(cmd)
}
fn launch(home: &Path, args: &[&str]) -> Result<Command> {
    let mut cmd = worker(home)?;
    cmd.args(["worker", "start"])
        .args(args)
        .env("ORCH_CODEX_SMART_MODEL", "smart-model")
        .env("ORCH_CURSOR_WORKER_MODEL", "cursor-model")
        .env("ORCH_GEMINI_SMART_MODEL", "gemini-model")
        .env("ORCH_PI_MODELS", "local/q,remote/DeepSeek")
        .env("ORCH_PI_DEEPSEEK", "1");
    Ok(cmd)
}
pub(super) fn checks() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let args = ok(launch(home, &["fix", "p", "smart-reviewer"])?.output()?)?;
    assert_eq!(
        args.trim(),
        "agent start fix --kind codex --pane p -- --no-daemon --dangerously-bypass-hook-trust --model smart-model -c allow_login_shell=false -c model_reasoning_effort=high"
    );
    let args = ok(launch(
        home,
        &["--provider", "cursor", "fix", "p", "smart", "--no-trust"],
    )?
    .output()?)?;
    assert!(args.ends_with("--model cursor-model\n"));
    let args = ok(launch(home, &["--provider", "claude", "fix", "p", "opus"])?.output()?)?;
    assert!(args.ends_with("--model opus\n"));
    for bad in ["architect-job", "A", "bad/name"] {
        assert_eq!(
            launch(home, &[bad, "p", "worker"])?.output()?.status.code(),
            Some(2)
        );
    }
    messages(home)?;
    pi(home)?;
    gemini(home)
}
fn pi(home: &Path) -> Result {
    let base = ["--provider", "pi", "fix", "p", "local/q"];
    let args = ok(launch(home, &base)?.output()?)?;
    assert!(args.ends_with("--provider local --model q --models local/q\n"));
    for bad in [
        "--resume",
        "--model=evil",
        "-e",
        "--api-key",
        "deepseek",
        "--session",
        "--provider",
    ] {
        assert_eq!(
            launch(home, &base)?.arg(bad).output()?.status.code(),
            Some(2)
        );
    }
    let remote = ["--provider", "pi", "fix", "p", "remote/DeepSeek"];
    let git = |args: &[&str]| repo(home, args);
    ok(git(&["init", "-q"])?)?;
    assert_eq!(launch(home, &remote)?.output()?.status.code(), Some(1));
    let file = ".orchestration.local.toml";
    fs::write(home.join(file), "[pi]\ndeepseek=true\n")?;
    ok(launch(home, &remote)?.output()?)?;
    linked(home, &remote)?;
    ok(git(&["add", "-f", file])?)?;
    assert_eq!(launch(home, &remote)?.output()?.status.code(), Some(1));
    Ok(())
}

fn gemini(home: &Path) -> Result {
    let report = home.join("report");
    let mut cmd = launch(home, &["--provider", "gemini", "fix", "p", "worker"])?;
    cmd.arg(&report);
    assert_eq!(cmd.output()?.status.code(), Some(1));
    let plugin = home.join(".gemini/config/plugins/ai-agent-orchestration");
    fs::create_dir_all(plugin.join("rules"))?;
    for file in ["plugin.json", "hooks.json", "rules/AGENTS.md"] {
        fs::write(plugin.join(file), "{}")?;
    }
    fs::create_dir_all(home.join(".local/bin"))?;
    let wrapper = home.join(".local/bin/orch-signal-agy");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_orch"), &wrapper)?;
    let args = ok(cmd.output()?)?;
    assert!(args.contains("--model gemini-model --mode accept-edits --add-dir"));
    assert!(report.is_dir());
    assert!(home.join(".claude/heavy-slots").is_dir());
    let data = fs::read_to_string(home.join(".gemini/antigravity-cli/settings.json"))?;
    assert!(data.contains(&home.canonicalize()?.display().to_string()));
    restricted(home, &wrapper)?;
    let out = Command::new(wrapper).args(["answer", "secret"]).output()?;
    assert_eq!(out.status.code(), Some(2));
    assert!(!String::from_utf8(out.stderr)?.contains("secret"));
    Ok(())
}
fn linked(home: &Path, args: &[&str]) -> Result {
    let git = |args: &[&str]| repo(home, args);
    ok(git(&[
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "user.name=test",
        "commit",
        "--allow-empty",
        "-m",
        "fixture",
    ])?)?;
    ok(git(&["worktree", "add", "-b", "side", "side"])?)?;
    let side = home.join("side");
    let mut cmd = launch(home, args)?;
    cmd.env("PANE_DIR", &side)
        .env("GIT_DIR", home.join(".git"))
        .env("GIT_WORK_TREE", home);
    ok(cmd.output()?)?;
    fs::write(
        side.join(".orchestration.local.toml"),
        "[pi]\ndeepseek=false\n",
    )?;
    assert_eq!(cmd.output()?.status.code(), Some(1));
    Ok(())
}
fn restricted(home: &Path, wrapper: &Path) -> Result {
    let binary = home.join("fake-herdr");
    std::os::unix::fs::symlink(env::current_exe()?, &binary)?;
    fs::write(
        home.join(".claude/orchestration.toml"),
        format!("[herdr]\nbin = '{}'\n", binary.display()),
    )?;
    let wrong = home.join("orch-signal-agy");
    std::os::unix::fs::symlink(wrapper, &wrong)?;
    let bad = Command::new(wrong).env_clear().arg("heartbeat").output()?;
    assert_eq!(bad.status.code(), Some(2));
    for tool in ["orch-signal", "ps", "env", "readlink", "dirname", "bash"] {
        std::os::unix::fs::symlink("/usr/bin/false", home.join(tool))?;
    }
    let out = Command::new(wrapper)
        .env_clear()
        .env("PATH", home)
        .env("BASH_ENV", "/missing")
        .env("BASH_FUNC_readlink%%", "() { exit 1; }")
        .env("HERDR_PANE_ID", "other")
        .env("ORCH_CONFIG", "/missing")
        .env("HERDR_BIN_PATH", "/missing")
        .args(["heartbeat", "--new-job"])
        .output()?;
    ok(out)?;
    let data = super::record(&super::files(home), "pane-")?;
    assert!(data["recovered_from"].is_null());
    assert_eq!(data["kind"], "heartbeat");
    Ok(())
}
pub(super) fn repo(home: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("git")
        .env_clear()
        .env("HOME", home)
        .current_dir(home)
        .args(args)
        .output()
}

fn messages(home: &Path) -> Result {
    let config = home.join("settings.toml");
    fs::write(&config, "")?;
    let mut cmd = worker(home)?;
    cmd.args(["worker", "start", "fix", "p", "smart"])
        .env("ORCH_CONFIG", &config);
    let out = cmd.output()?;
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stderr)?,
        format!(
            "orch worker start --provider codex: set models.codex_smart (ORCH_CODEX_SMART_MODEL) in {}\n",
            config.display()
        )
    );
    let out = cmd.env("ORCH_PROVIDERS", "claude").output()?;
    assert_eq!(
        String::from_utf8(out.stderr)?,
        format!(
            "orch worker start --provider codex: codex is off; add \"codex\" to providers.enabled (ORCH_PROVIDERS) in {}\n",
            config.display()
        )
    );
    let out = launch(home, &["--provider", "pi", "fix", "p", "oops"])?.output()?;
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr)?.contains("models.pi_models (ORCH_PI_MODELS) in "));
    Ok(())
}

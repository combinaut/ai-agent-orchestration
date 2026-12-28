use super::super::start::repo;
use super::{Command, Path, Result, env, fs, launch, ok, refused, symlink};
fn pi(home: &Path, tier: &str) -> Result<Command> {
    launch(home, "pi", tier)
}
pub(super) fn checks(home: &Path) -> Result {
    let mut cmd = pi(home, "worker")?;
    refused(
        cmd.env("ORCH_PROVIDERS", "codex"),
        2,
        "must include \"claude\"",
    )?;
    cmd.env_remove("ORCH_PROVIDERS");
    let path = home.join("providers.toml");
    fs::write(
        &path,
        "[providers]\nenabled=['pi']\n[models]\npi_worker='local/q'",
    )?;
    refused(cmd.env("ORCH_CONFIG", path), 2, "must include \"claude\"")?;
    for model in ["only", "/deepseek"] {
        refused(
            pi(home, "worker")?.env("ORCH_PI_WORKER_MODEL", model),
            1,
            "provider/model-id",
        )?;
    }
    forbidden(home)?;
    listed(home)?;
    herdr(home)?;
    consent(home)
}
fn forbidden(home: &Path) -> Result {
    for arg in [
        "-e",
        "--extension",
        "--extension=x",
        "--api-key",
        "--session",
        "--session-id",
        "--session-id=x",
        "--session-dir",
        "--fork",
        "--resume",
        "--continue",
        "-r",
        "-c",
        "-a",
        "--approve",
    ] {
        refused(
            pi(home, "worker")?
                .env("ORCH_PI_WORKER_MODEL", "local/q")
                .arg(arg),
            2,
            "forbidden",
        )?;
    }
    Ok(())
}

fn listed(home: &Path) -> Result {
    let models = "local/q,local/a b,local/*,other/y";
    fs::create_dir(home.join("local"))?;
    fs::write(home.join("local/evil"), "")?;
    for id in [
        "big",
        "local",
        "local/q2",
        "local/w",
        "q",
        "local/a",
        "b",
        "local/evil",
        "local/a b",
        "local/*",
        "?ocal/q",
        "[l]ocal/q",
        "local/q,other/y",
        "*",
    ] {
        refused(
            pi(home, id)?
                .current_dir(home)
                .env("ORCH_PI_MODELS", models)
                .env("ORCH_PI_WORKER_MODEL", "local/w"),
            2,
            "ORCH_PI_MODELS",
        )?;
    }
    refused(
        pi(home, "worker")?.env("ORCH_PI_MODELS", "local/q"),
        1,
        "pi is not configured",
    )?;
    let out = pi(home, "local/q")?
        .env("ORCH_PI_MODELS", "local/q")
        .args(["--thinking", "low"])
        .output()?;
    assert!(ok(out)?.ends_with("--provider local --model q --models local/q --thinking low\n"));
    Ok(())
}
fn herdr(home: &Path) -> Result {
    let mut cmd = pi(home, "worker")?;
    cmd.env("PATH", home)
        .env_remove("HERDR_BIN_PATH")
        .env("ORCH_PI_WORKER_MODEL", "local/q");
    refused(&mut cmd, 1, "herdr")?;
    let config = home.join("herdr.toml");
    fs::write(
        &config,
        format!("[herdr]\nbin='{}'\n", env::current_exe()?.display()),
    )?;
    cmd.env("ORCH_CONFIG", config);
    ok(cmd.output()?)?;
    symlink("/usr/bin/false", home.join("herdr"))?;
    ok(cmd.output()?)?;
    Ok(())
}
fn consent(home: &Path) -> Result {
    let refused = |cmd: &mut Command, code, needle: &str| {
        super::check_refusal(cmd, code, needle, "pane get p\n")
    };
    ok(repo(home, &["init", "-q"])?)?;
    let opted = home.join("opted");
    ok(repo(home, &["init", "-q", "opted"])?)?;
    let yes = "[pi]\ndeepseek=true\n";
    fs::write(opted.join(".orchestration.local.toml"), yes)?;
    fs::write(home.join(".orchestration.toml"), yes)?;
    ok(repo(home, &["add", "-f", ".orchestration.toml"])?)?;
    let mut cmd = pi(home, "smart")?;
    cmd.env("ORCH_PI_SMART_MODEL", "deepseek/id");
    refused(&mut cmd, 1, "DeepSeek is off")?;
    refused(
        cmd.env("ORCH_PI_DEEPSEEK", "1"),
        1,
        "Only the user can opt a repo in",
    )?;
    refused(
        cmd.env("GIT_DIR", opted.join(".git")),
        1,
        "do not edit the file",
    )?;
    cmd.env("ORCH_PI_SMART_MODEL", "remote/DeepSeek/id");
    refused(&mut cmd, 1, "DeepSeek is off")?;
    fs::write(home.join(".orchestration.local.toml"), yes)?;
    assert!(ok(cmd.output()?)?.contains("--provider remote --model DeepSeek/id"));
    fs::write(home.join(".git/index"), "bad index")?;
    refused(&mut cmd, 1, "DeepSeek is off")
}

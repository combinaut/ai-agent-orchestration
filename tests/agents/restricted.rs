use super::{Command, Path, Result, env, files, fs, ok, record};
pub(super) fn restricted(home: &Path, wrapper: &Path) -> Result {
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
        .env("PYTHONPATH", "/missing")
        .env("PYTHONHOME", "/missing")
        .env("HERDR_SOCKET_PATH", "/tmp/test.sock")
        .env("BASH_FUNC_readlink%%", "() { exit 1; }")
        .env("HERDR_PANE_ID", "other")
        .env("ORCH_CONFIG", "/missing")
        .env("HERDR_BIN_PATH", "/missing")
        .args(["heartbeat", "--new-job"])
        .output()?;
    ok(out)?;
    let data = record(&files(home), "pane-")?;
    assert!(data["recovered_from"].is_null());
    assert_eq!(data["kind"], "heartbeat");
    Ok(())
}

pub(super) fn check_environment() -> Result {
    if env::var_os("CALLER").is_some() {
        return Ok(());
    }
    assert_eq!(env::current_dir()?, Path::new("/"));
    assert_eq!(env::var("HERDR_SOCKET_PATH")?, "/tmp/test.sock");
    assert!(
        Path::new(&env::var("HOME")?)
            .join("fake-herdr")
            .is_symlink()
    );
    for (key, _) in env::vars_os() {
        let name = key.to_string_lossy();
        assert!(
            !name.starts_with("ORCH_") && !name.starts_with("PYTHON"),
            "{name}"
        );
        assert!(!matches!(
            name.as_ref(),
            "BASH_ENV" | "BASH_FUNC_readlink%%" | "HERDR_BIN_PATH" | "HERDR_PANE_ID"
        ));
    }
    Ok(())
}

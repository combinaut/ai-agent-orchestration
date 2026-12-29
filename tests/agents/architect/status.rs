use super::{Result, cmd, fs, ok};

pub(super) fn checks() -> Result {
    parked_status_path()?;
    hyphenated_status_aliases()?;
    reused_workspace_archives_stale_status()?;
    failed_metadata_keeps_the_workspace_name()
}

fn hyphenated_status_aliases() -> Result {
    for name in [
        "arch-Go-Test",
        "architect-Go-Test",
        "arch-Go::Test",
        "architect-Go::Test",
    ] {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path();
        let dir = home.join("status");
        fs::create_dir(&dir)?;
        let source = dir.join(format!("{name}.md"));
        fs::write(&source, "## Next\n- Work\n")?;
        ok(cmd(home)?
            .args(["status-path", "w3"])
            .env("ORCH_USER_TODO_STATUS_DIR", &dir)
            .output()?)?;
        assert!(!source.exists(), "{name}");
        assert!(dir.join("workspace-w3.md").exists());
    }
    Ok(())
}

fn failed_metadata_keeps_the_workspace_name() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let log = home.join("calls");
    for scope in ["pane", "workspace"] {
        fs::write(&log, "")?;
        let out = cmd(home)?
            .args(["start", "go", "--workspace", "w4"])
            .env("FAIL_METADATA", scope)
            .output()?;
        let calls = fs::read_to_string(&log)?;
        assert!(!out.status.success());
        assert!(!calls.contains("workspace rename"), "{calls}");
        assert!(calls.ends_with("pane close w4:p2\n"), "{calls}");
        assert!(String::from_utf8(out.stderr)?.contains(&format!("{scope} metadata")));
    }
    Ok(())
}

fn parked_status_path() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let dir = home.join("status");
    fs::create_dir(&dir)?;
    let source = dir.join("arch-billing.md");
    let other = dir.join("arch-other.md");
    let text = "Paused: parked workspace=w4\n## Waits on the user\n- Old wait\n";
    fs::write(&source, text)?;
    fs::write(&other, "Paused: parked workspace=w40\n")?;
    let path = ok(cmd(home)?
        .args(["status-path", "w4"])
        .env("ORCH_USER_TODO_STATUS_DIR", &dir)
        .output()?)?;
    assert_eq!(fs::read_to_string(path.trim())?, text);
    assert!(!source.exists());
    assert!(other.exists());
    Ok(())
}

fn reused_workspace_archives_stale_status() -> Result {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let dir = home.join("status");
    fs::create_dir(&dir)?;
    let stale = dir.join("workspace-w2.md");
    let text = "## Waits on the user\n- Stale wait\n";
    fs::write(&stale, text)?;
    ok(cmd(home)?
        .args(["start", "go"])
        .env("ORCH_ARCHITECT_EFFORT", "high")
        .env("ORCH_USER_TODO_STATUS_DIR", &dir)
        .output()?)?;
    assert!(!stale.exists());
    let archived = fs::read_dir(dir)?
        .find_map(|entry| {
            let path = entry.ok()?.path();
            path.file_name()?
                .to_str()?
                .starts_with("workspace-w2.md.")
                .then_some(path)
        })
        .ok_or("missing archived status")?;
    assert_eq!(fs::read_to_string(archived)?, text);
    Ok(())
}

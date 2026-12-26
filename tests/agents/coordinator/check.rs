use super::*;

pub(super) fn check(case: &str, inside: bool) -> Result {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let log = home.join("calls");
    let _competitor = server::competitor(home, case)?;
    let signed_out = case == "signed-out";
    symlink("/usr/bin/false", home.join("launchctl"))?;
    let claude = if signed_out {
        "/usr/bin/false"
    } else {
        "/usr/bin/true"
    };
    if case != "missing-claude" {
        symlink(claude, home.join("claude"))?;
    }
    let out = worker(home)?
        .arg("start")
        .env("PATH", home)
        .env("HERDR_MARK", &log)
        .env("START_CASE", case)
        .env("HERDR_ENV", if inside { "1" } else { "0" })
        .output()?;
    if case == "missing-claude" {
        assert!(!out.status.success());
        assert!(String::from_utf8(out.stderr)?.contains("Install Claude"));
        return Ok(());
    }
    if signed_out {
        assert!(!out.status.success());
        let error = String::from_utf8(out.stderr)?;
        assert_eq!(error.lines().count(), 1);
        assert!(error.contains("claude auth login"));
        assert!(!log.exists());
        return Ok(());
    }
    verify(case, home, &ok(out)?, &fs::read_to_string(log)?);
    assert_eq!(home.join("attached").exists(), !inside);
    Ok(())
}

fn verify(case: &str, home: &Path, output: &str, calls: &str) {
    if case == "trust" {
        assert!(output.contains(&format!(
            "Pane n: Claude asks whether you trust {}.",
            home.display()
        )));
    }
    let existing = case == "running";
    assert_eq!(output.contains("already running"), existing);
    assert_eq!(calls.contains("agent focus p"), existing);
    assert_eq!(calls.matches("agent start").count(), usize::from(!existing));
    assert_eq!(
        calls.contains("workspace create"),
        !existing && !reuses(case),
        "{case}: {calls}"
    );
    assert_eq!(calls.contains("server\n"), boots(case), "{case}: {calls}");
    if case == "race" {
        assert!(calls.contains("pane read p"), "{calls}");
    }
}

pub(super) fn missing_herdr(home: &Path) -> Result {
    let missing = worker(home)?
        .arg("start")
        .env("PATH", home)
        .env("HERDR_BIN_PATH", "/nope/herdr")
        .output()?;
    assert_eq!(
        String::from_utf8(missing.stderr)?,
        "orch start: Herdr not found at /nope/herdr. Run orch setup.\n"
    );
    Ok(())
}

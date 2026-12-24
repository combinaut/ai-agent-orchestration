use super::{Error, Result, capture, isolated, wait};
use std::{fs, path::Path, time::Duration};
use subprocess::Exec;

fn test_git(home: &Path) -> Exec {
    isolated()
        .cwd(home)
        .env("HOME", home)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
}

fn repository(home: &Path, config: &str) -> Result<()> {
    assert!(capture(test_git(home).arg("init"), Duration::from_secs(5))?.0);
    fs::write(home.join(".git/config"), config)?;
    Ok(())
}

#[test]
fn isolated_git_disables_repository_signature_settings() -> Result<()> {
    let home = tempfile::tempdir()?;
    repository(
        home.path(),
        "[log]\nshowSignature = true\n[gpg]\nprogram = /unavailable\n",
    )?;
    for (key, expected) in [("log.showSignature", "false"), ("gpg.program", "false")] {
        let command = test_git(home.path()).args(["config", "--get", key]);
        let (ok, value) = capture(command, Duration::from_secs(5))?;
        assert!(ok);
        assert_eq!(value.trim(), expected, "{key}");
    }
    Ok(())
}

#[test]
fn isolated_git_disables_fetching_from_promisor_remotes() -> Result<()> {
    let home = tempfile::tempdir()?;
    let trace = home.path().join("trace.jsonl");
    repository(
        home.path(),
        "[core]\nrepositoryFormatVersion = 1\n[extensions]\npartialClone = origin\n[remote \"origin\"]\npromisor = true\nuploadpack = /unavailable\n",
    )?;
    let git = test_git(home.path())
        .env("GIT_TRACE2_EVENT", &trace)
        .env("GIT_TRACE2_ENV_VARS", "GIT_NO_LAZY_FETCH")
        .args(["rev-parse", "--git-dir"]);
    assert!(capture(git, Duration::from_secs(5))?.0);
    let events: Vec<serde_json::Value> = fs::read_to_string(trace)?
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(
        events
            .iter()
            .any(|row| row["param"] == "GIT_NO_LAZY_FETCH" && row["value"] == "1")
    );
    Ok(())
}

#[test]
fn reports_deadline() -> Result<()> {
    let job = Exec::cmd("sleep").arg("2").start()?;
    assert!(matches!(
        wait(&job, Duration::from_millis(25)),
        Err(Error::GitTimeout)
    ));
    Ok(())
}

#[test]
fn kills_child_on_timeout() -> Result<()> {
    let job = Exec::cmd("sleep").arg("2").start()?;
    assert!(wait(&job, Duration::from_millis(25)).is_err());
    assert!(!job.wait()?.success());
    Ok(())
}

#[test]
fn captures_large_stdout_and_discards_stderr() -> Result<()> {
    let command = Exec::cmd("sh").args([
        "-c",
        "head -c 16777217 /dev/zero >&2 & head -c 16777217 /dev/zero; wait",
    ]);
    let (success, output) = capture(command, Duration::from_secs(5))?;
    assert!(success);
    assert_eq!(output.len(), 16 * 1024 * 1024 + 1);
    Ok(())
}

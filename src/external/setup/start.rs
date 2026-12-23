use super::{Error, child};
use crate::external::agents::gemini::onboarding_complete;
use std::{path::Path, process::Command};

pub(crate) fn gemini_onboarding(home: &Path) -> Result<(), Error> {
    complete_gemini_onboarding(home, &mut Command::new("agy"))
}

fn complete_gemini_onboarding(home: &Path, command: &mut Command) -> Result<(), Error> {
    if onboarding_complete(home) {
        return Ok(());
    }
    println!(
        "Review Antigravity's Terms of Service & Data Use in this terminal. Exit Antigravity when finished."
    );
    let dir = tempfile::tempdir()?;
    let status = command.current_dir(dir.path()).status()?;
    if !status.success() || !onboarding_complete(home) {
        return Err(Error::Probe(
            "Gemini first-run consent not done: run orch setup".into(),
        ));
    }
    Ok(())
}

pub(crate) fn signed_in(id: &str) -> bool {
    let (program, args) = match id {
        "claude" => ("claude", ["auth", "status"]),
        "codex" => ("codex", ["login", "status"]),
        "gemini" => ("agy", ["usage", "--json"]),
        _ => return false,
    };
    child::run(program, |cmd| cmd.args(args)).is_ok_and(|out| out.status.success())
}

pub(crate) fn run_logins(logins: &[(&str, &str, &[&str])]) -> Result<(), Error> {
    for &(label, program, args) in logins {
        let cmd_text = if args.is_empty() {
            program.to_owned()
        } else {
            format!("{program} {}", args.join(" "))
        };
        let status = Command::new(program).args(args).status().map_err(|_| {
            Error::Probe(format!(
                "{label} sign-in could not start. Run `{cmd_text}` and then `orch start`."
            ))
        })?;
        if !status.success() {
            return Err(Error::Probe(format!(
                "{label} sign-in did not finish. Run `{cmd_text}` and then `orch start`."
            )));
        }
    }
    Ok(())
}

pub(crate) fn start() -> Result<(), Error> {
    let status = Command::new(std::env::current_exe()?)
        .arg("start")
        .status()
        .map_err(|_| {
            Error::Probe("Installed, but orch start could not start. Run `orch start`.".into())
        })?;
    if !status.success() {
        return Err(Error::Probe(
            "Installed, but orch start could not finish. Run `orch start` after fixing the issue above.".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Command, complete_gemini_onboarding, run_logins};

    #[test]
    fn gemini_onboarding_requires_the_native_completion_record() {
        let home = tempfile::tempdir().unwrap();
        let cache = home.path().join(".gemini/antigravity-cli/cache");
        std::fs::create_dir_all(&cache).unwrap();
        let mut leaves_without_consent = Command::new("/usr/bin/true");
        assert!(complete_gemini_onboarding(home.path(), &mut leaves_without_consent).is_err());
        let mut accepts = Command::new("/bin/sh");
        accepts
            .args([
                "-c",
                r#"printf '%s' '{"onboardingComplete":true}' > "$1""#,
                "fake-agy",
            ])
            .arg(cache.join("onboarding.json"));
        complete_gemini_onboarding(home.path(), &mut accepts).unwrap();
        let mut unavailable = Command::new(home.path().join("removed-agy"));
        complete_gemini_onboarding(home.path(), &mut unavailable).unwrap();
    }

    #[test]
    fn run_logins_succeeds_and_maps_failure_without_exit_code() {
        run_logins(&[("Claude", "true", &[])]).unwrap();

        let err = run_logins(&[("Codex", "false", &[])])
            .unwrap_err()
            .to_string();
        assert!(err.contains("Codex sign-in did not finish"), "{err}");
        assert!(err.contains("Run `false`"), "{err}");
        assert!(!err.contains("exit status"), "{err}");
    }
}

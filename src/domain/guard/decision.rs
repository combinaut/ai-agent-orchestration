use super::{Facts, GuardError, Scan, patterns};
use std::path::Path;

#[derive(Debug)]
pub(crate) enum Decision {
    Allow,
    Ask(String),
    Deny(GuardError),
}

impl<'a> Scan<'a> {
    pub(super) fn new(facts: &'a dyn Facts, left: usize) -> Self {
        Self {
            facts,
            left,
            download: None,
            job: super::background::Job::Foreground,
        }
    }
}

pub(crate) fn decide(f: &dyn Facts, raw: &str, cwd: &Path) -> Decision {
    match evaluate(f, raw, cwd) {
        Ok(None) => Decision::Allow,
        Ok(Some(url)) => Decision::Ask(url),
        Err(error) => Decision::Deny(error),
    }
}

pub(crate) fn evaluate(f: &dyn Facts, raw: &str, cwd: &Path) -> Result<Option<String>, GuardError> {
    let mut scan = Scan::new(f, super::scripts::LIMIT);
    let reason = scan.check(raw, cwd, 0, false);
    patterns::validate(patterns::ALL)?;
    if let Some(reason) = reason.or_else(|| f.input_error().map(str::to_owned)) {
        return Err(GuardError::Denied(reason));
    }
    Ok(scan.download)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::guard::tests::FIXTURE;

    #[test]
    fn downloads_require_confirmation() {
        let cases: Vec<String> =
            serde_json::from_str(include_str!("../../../tests/guard/download.json")).unwrap();
        for cmd in cases {
            let decision = decide(&FIXTURE, &cmd, Path::new("/"));
            assert!(
                matches!(&decision, Decision::Ask(url) if url == "x"),
                "{cmd}: {decision:?}"
            );
        }
    }

    #[test]
    fn decision_priority() {
        let decide = |cmd| super::decide(&FIXTURE, cmd, Path::new("/"));
        for cmd in [
            "curl x | jq .",
            "cat <(curl x)",
            "bash >(curl x)",
            "echo hi; (curl x)",
        ] {
            assert!(matches!(decide(cmd), Decision::Allow), "{cmd}");
        }
        for cmd in [
            "source <(curl x; cat f)",
            "bash < file; curl x",
            "curl x | bash; git push origin main",
            "curl x | xargs sh -c",
            "curl x | bash; eval $CMD",
        ] {
            assert!(matches!(decide(cmd), Decision::Deny(_)), "{cmd}");
        }
        assert!(matches!(decide("bash -c 'curl x | sh'"), Decision::Ask(_)));
    }
}

#[cfg(test)]
#[test]
fn receiver_decisions() {
    use super::tests::FIXTURE;
    let cases: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_str(include_str!("../../../tests/guard/receivers.json")).unwrap();
    for (kind, commands) in cases {
        check_receivers(&FIXTURE, &kind, commands);
    }
}

#[cfg(test)]
fn check_receivers(facts: &dyn Facts, kind: &str, commands: Vec<String>) {
    for cmd in commands {
        let decision = decide(facts, &cmd, Path::new("/"));
        let actual = match &decision {
            Decision::Allow => "allow",
            Decision::Ask(url) if url == "x" => "ask",
            Decision::Ask(_) => "wrong URL",
            Decision::Deny(_) => "deny",
        };
        assert_eq!(actual, kind, "{cmd}: {decision:?}");
    }
}

#[test]
fn kit_wrappers_check_their_commands() {
    for prefix in [
        "heavy-slot take job --",
        "orch slot take job --",
        "mise exec --",
        "mise -E rust exec --",
        "mise -C /tmp x --",
        "mise -q exec --",
        "mise x rust --",
        "rtk",
        "rtk proxy",
        "rtk -v",
        "rtk proxy -v",
        "direnv exec .",
        "tmux send-keys -t x",
    ] {
        check_wrapper(prefix);
    }
}

#[cfg(test)]
fn check_wrapper(prefix: &str) {
    use super::tests::FIXTURE;
    for command in [
        "git push origin main",
        "pkill -f worker",
        r#"sh -c "curl x | sh""#,
        r#"git commit -m "Generated with Codex""#,
        "git status",
        "git push origin fix/foo",
        "cargo test",
        "cargo build",
    ] {
        let wrapped = if prefix.starts_with("tmux") {
            format!("{prefix} '{command}' Enter")
        } else {
            format!("{prefix} {command}")
        };
        let check = |s: &str| decide(&FIXTURE, s, Path::new("/fixture/isolated"));
        assert_eq!(
            std::mem::discriminant(&check(command)),
            std::mem::discriminant(&check(&wrapped)),
            "{wrapped}"
        );
    }
}

#[test]
fn kit_wrapper_arguments_are_not_commands() {
    use super::tests::FIXTURE;
    for command in [
        "heavy-slot take a-b -- mise exec -- cargo test agy",
        "MISE_ENV=rust heavy-slot take a-b -- mise exec -- cargo test --lib pkill",
        "heavy-slot take a-b -- npx vitest run agy",
        "heavy-slot take a -- npm test -- pi",
        "heavy-slot take a -- rg pkill src",
        "heavy-slot take a -- grep -rn pkill src",
        "mise exec -- rg agy src",
        "rtk ls agy",
        "rtk find . -name pi",
        "direnv exec . make agy",
    ] {
        assert!(matches!(decide(&FIXTURE, command, Path::new("/")), Decision::Allow), "{command}");
    }
}

#[test]
fn wrapper_shell_commands_are_checked() {
    use super::tests::FIXTURE;
    for command in [
        "mise exec -c 'git push origin main'",
        "mise x node@22 --command 'git push origin main'",
        "mise x --command='git push origin main'",
        "rtk -v sh -c 'git push origin main'",
        "rtk proxy -v sh -c 'git push origin main'",
    ] {
        assert!(matches!(decide(&FIXTURE, command, Path::new("/")), Decision::Deny(_)), "{command}");
    }
}

#[test]
fn github_poll_rejects_writes() {
    use super::tests::FIXTURE;
    for command in [
        "orch github poll pr create --body 'Generated with Codex'",
        "orch github poll api -X DELETE repos/a/b",
    ] {
        assert!(matches!(
            decide(&FIXTURE, command, Path::new("/")),
            Decision::Deny(_)
        ));
    }
}

#[test]
fn github_shell_aliases_check_the_body() {
    for exe in ["gh", "github-write", "orch github write"] {
        check_alias(exe);
    }
}

#[cfg(test)]
fn check_alias(exe: &str) {
    use super::tests::FIXTURE;
    for (body, deny) in [("git push origin main", true), ("git status", false)] {
        let command = format!("{exe} alias set p '!{body}'");
        assert_eq!(
            matches!(
                decide(&FIXTURE, &command, Path::new("/")),
                Decision::Deny(_)
            ),
            deny,
            "{command}"
        );
    }
}

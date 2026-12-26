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

#[cfg(test)]
mod wrappers;

#[test]
fn poll_defers_expanded_arguments_to_the_cli() {
    use super::tests::FIXTURE;
    for command in [
        "orch github poll \"$@\"",
        "orch github poll api graphql -f query=\"$Q\"",
        "orch github poll api graphql -f query=\"$(cat q.graphql)\"",
        "orch github poll api graphql -F query=@q.graphql",
    ] {
        assert!(
            matches!(decide(&FIXTURE, command, Path::new("/")), Decision::Allow),
            "{command}"
        );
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
    check_alias_body(exe, "git push origin main", true);
    check_alias_body(exe, "git status", false);
}

#[cfg(test)]
fn check_alias_body(exe: &str, body: &str, deny: bool) {
    use super::tests::FIXTURE;
    for alias in [
        format!("p '!{body}'"),
        format!("--clobber p '!{body}'"),
        format!("-s p '{body}'"),
        format!("--shell p '{body}'"),
        format!("p --shell '{body}'"),
    ] {
        let command = format!("{exe} alias set {alias}");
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

use super::{Decision, Path, decide};
use crate::domain::guard::tests::FIXTURE;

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
    for command in [
        "heavy-slot take a-b -- mise exec -- cargo test agy",
        "MISE_ENV=rust heavy-slot take a-b -- mise exec -- cargo test --lib pkill",
        "heavy-slot take a-b -- npx vitest run agy",
        "heavy-slot take a -- npm test -- pi",
        "heavy-slot take a -- rg pkill src",
        "heavy-slot take a -- grep -rn pkill src",
        "mise exec -- rg agy src",
        "rtk ls agy",
        "rtk find src -name pi",
        "direnv exec . make agy",
    ] {
        assert!(
            matches!(decide(&FIXTURE, command, Path::new("/")), Decision::Allow),
            "{command}"
        );
    }
}

#[test]
fn wrapper_shell_commands_are_checked() {
    for command in [
        "mise exec -c 'git push origin main'",
        "mise x node@22 --command 'git push origin main'",
        "mise x --command='git push origin main'",
        "rtk -v sh -c 'git push origin main'",
        "rtk proxy -v sh -c 'git push origin main'",
    ] {
        assert!(
            matches!(decide(&FIXTURE, command, Path::new("/")), Decision::Deny(_)),
            "{command}"
        );
    }
}

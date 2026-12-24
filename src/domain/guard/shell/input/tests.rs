use crate::domain::guard::{
    UNKNOWN_INPUT,
    tests::{FIXTURE, denial},
};
use std::path::Path;

#[test]
fn opaque_input() {
    for cmd in [
        "bash < install.sh",
        "bash < <(date)",
        "bash <<< $cmd",
        "bash <<< a <<< b",
        "bash <<EOF <<< ok\na\nEOF",
        "echo $cmd | bash",
        "produce url | sh",
        "produce url |\n sh",
        "produce url | (sh)",
        "cat f | sh",
        "echo ok | cat f | sh",
        "tee log | bash",
        "cat | bash",
        "echo ok | bash | bash",
        "echo ok | xargs echo | sh",
        "sh <&3",
        "produce url | bash -e /dev/stdin",
        "produce url |& sh -",
        "date | source /dev/stdin",
        "produce x | busybox sh",
        "produce x | bash -c bash",
        "curl x | xargs sh -c",
        "eval echo $program",
        r#"bash -c "prefix $(curl x)""#,
        r#"eval "$cmd""#,
    ] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(UNKNOWN_INPUT),
            "{cmd}"
        );
    }
}

#[test]
fn shell_names_as_data() {
    for cmd in ["produce url | grep -c bash", "produce url | grep sh"] {
        assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None, "{cmd}");
    }
}

#[test]
fn safe_input() {
    for cmd in [
        "bash",
        "produce url | cat; bash",
        "echo hi | busybox sh",
        "produce url | busybox cat",
        "echo hi | fish",
        "cat file | parallel echo",
        "produce url | bash ./bash",
        "curl url | xargs sh script.sh",
        "echo git push origin main > a.sh; bash b.sh",
        "echo git push origin main > a.sh; echo hi > a.sh; sh a.sh",
        "echo hi | tee a.sh; bash a.sh",
        "echo hi > a.sh; bash a.sh",
        "echo '@(git push origin main)'",
        r#"eval "$(echo git status)""#,
        r#"bash -c "$(echo git status)""#,
        "echo git push origin main | eval",
        "echo hi | bash; bash",
        "echo hello | bash",
        "printf '%s' true | sh",
        "echo ok | tee log | cat | sh",
        "produce url | sh -c true",
        "produce url | sh script.sh",
        "produce url | source script",
        "bash 3<file",
        "bash 3< <(date)",
        "bash > >(cat)",
        "echo ok | bash | cat",
        "echo ok | tee log | sh",
        "bash <<< 'git status'",
        "sh <<EOF\ntrue\nEOF",
    ] {
        assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None, "{cmd}");
    }
}

#[test]
fn indirect_commands() {
    let commands: Vec<String> =
        serde_json::from_str(include_str!("../../../../../tests/guard/indirect.json")).unwrap();
    let allowed: Vec<_> = commands
        .iter()
        .filter(|cmd| denial(&FIXTURE, cmd, std::path::Path::new("/fixture/isolated")).is_none())
        .collect();
    assert!(allowed.is_empty(), "{allowed:#?}");
}

#[test]
fn message_documents() {
    for command in [
        "git commit -m",
        "gh pr create --body",
        "gh pr comment 1 --body",
        "orch-signal done --summary",
    ] {
        let cmd = format!("{command} \"$(cat <<'EOF'\nfix: don't crash\nEOF\n)\"");
        assert_eq!(denial(&FIXTURE, &cmd, Path::new("/")), None, "{cmd}");
    }
    let cmd = "git commit -m \"$(cat <<'EOF'\ndon't\nEOF\ngit push origin main\n)\"";
    assert!(denial(&FIXTURE, cmd, Path::new("/")).is_some());
}

#[test]
fn quoted_documents_are_programs() {
    for shell in ["bash", "bash -s"] {
        let cmd = format!("{shell} <<'EOF'\necho \"$HOME\"\necho `date`\nEOF");
        assert_eq!(denial(&FIXTURE, &cmd, Path::new("/")), None, "{cmd}");
        let bad = cmd.replace("date", "git push origin main");
        assert!(denial(&FIXTURE, &bad, Path::new("/")).is_some());
    }
    let dynamic = "bash <<EOF\necho $HOME\nEOF";
    assert!(denial(&FIXTURE, dynamic, Path::new("/")).is_some());
}

#[test]
fn fixed_xargs_program() {
    let cmd = r#"git ls-files | xargs -n1 bash -c 'wc -l "$0"'"#;
    assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None);
    for cmd in [
        "date | xargs -I{} sh -c 'echo {}'",
        "date | xargs sh -c 'git push origin main'",
    ] {
        assert!(denial(&FIXTURE, cmd, Path::new("/")).is_some());
    }
}

#[test]
fn syntax_only_input() {
    for cmd in ["bash -n < ok.sh", "cat ok.sh | bash -n"] {
        assert_eq!(denial(&FIXTURE, cmd, Path::new("/")), None, "{cmd}");
    }
}

#[test]
fn xargs_supplies_the_command() {
    for cmd in [
        "cat cmds | xargs -i sh -c '{}'",
        r#"echo kill -9 -1 | xargs sh -c '"$@"' _"#,
        r#"cat cmds | xargs sh -c '"$*"' _"#,
        r#"cat cmds | xargs sh -c '"$1"' _ {}"#,
        r#"cat cmds | xargs sh -c 'true; "$2"' _"#,
    ] {
        assert!(denial(&FIXTURE, cmd, Path::new("/")).is_some(), "{cmd}");
    }
}

#[test]
fn interactive_or_reenabled_execution() {
    for cmd in [
        "bash -in < bad.sh",
        "bash -n +n < bad.sh",
        "cat bad.sh | bash -ni",
    ] {
        assert!(denial(&FIXTURE, cmd, Path::new("/")).is_some(), "{cmd}");
    }
}

#[test]
fn quoted_stdin_variants() {
    for header in ["bash - <<'EOF'", "cat <<'EOF' | bash"] {
        let cmd = format!("{header}\necho $HOME\nEOF");
        assert_eq!(denial(&FIXTURE, &cmd, Path::new("/")), None, "{cmd}");
        let bad = format!("{header}\necho $HOME\ngit push origin main\nEOF");
        assert!(denial(&FIXTURE, &bad, Path::new("/")).is_some());
    }
}

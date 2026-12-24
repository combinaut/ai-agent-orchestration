use crate::domain::guard::tests::{FIXTURE, denial};
use std::path::Path;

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
fn xargs_supplies_the_command() {
    for cmd in [
        "cat cmds | xargs -i sh -c '{}'",
        "cat cmds | xargs -iX sh -c X",
        "cat cmds | xargs -0i sh -c '{}'",
        "cat cmds | xargs -tiX sh -c X",
        "cat cmds | xargs --replace sh -c '{}'",
        "cat cmds | xargs --replace {} sh -c '{}'",
        "cat cmds | xargs --replace X sh -c X",
        "cat <<'EOF' | xargs -I{} bash -c '{}'\necho $HOME\nEOF",
        r#"echo kill -9 -1 | xargs sh -c '"$@"' _"#,
        r#"cat cmds | xargs sh -c '"$*"' _"#,
        r#"cat cmds | xargs sh -c '"$1"' _ {}"#,
        r#"cat cmds | xargs sh -c 'true; "$2"' _"#,
    ] {
        assert!(denial(&FIXTURE, cmd, Path::new("/")).is_some(), "{cmd}");
    }
}

#[test]
fn positional_command_after_prefix() {
    for prefix in [
        "exec",
        "command",
        "env A=1",
        "nohup",
        "sudo",
        "time",
        "timeout 5",
        "X=1",
        "!",
        "{",
        ">x",
        "2>&1",
        "if true; then",
        "for i in 1; do",
    ] {
        let cmd = format!("cat cmds | xargs sh -c '{prefix} \"$@\"' _");
        assert!(denial(&FIXTURE, &cmd, Path::new("/")).is_some(), "{cmd}");
    }
}

#[test]
fn positional_redirect_targets() {
    for code in [
        r#"jq . "$1" > "$1.tmp""#,
        r#"wc -l < "$1""#,
        r#"bash -n "$1" 2>"$1.err""#,
        r#"date >> "$1""#,
        r#"cat <<< "$1""#,
    ] {
        let cmd = format!("ls | xargs -n1 sh -c '{code}' _");
        assert_eq!(denial(&FIXTURE, &cmd, Path::new("/")), None, "{cmd}");
    }
}

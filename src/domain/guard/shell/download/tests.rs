use super::super::command;
use crate::domain::guard::{NESTING, Scan, tests::FIXTURE};
use std::path::Path;

#[test]
fn positional_arguments() {
    for cmd in [
        "source -- a.sh git status",
        ". a.sh git status",
        "sh -s -- git status",
        "bash -c true git status",
        "bash -e a.sh git status",
        "python3 -I - git status",
        "node --eval true git status",
        "perl -m - git status",
        "./a.sh git status",
    ] {
        assert_eq!(
            command(cmd)[0].arguments().as_deref(),
            Some("git status"),
            "{cmd}"
        );
    }
}

#[test]
fn script_arguments_count_towards_nesting() {
    let mut scan = Scan::new(&FIXTURE, 65536);
    let result = scan.check("curl x > a; sh a true", Path::new("/"), 8, false);
    assert_eq!(result.as_deref(), Some(NESTING));
}

#[test]
fn separate_commands_are_not_arguments() {
    for cmd in [
        "bash <(curl x); echo ok",
        "bash <(curl x); (echo ok)",
        "bash <(curl x) && echo ok",
    ] {
        assert!(command(cmd)[0].stdin_script.is_empty(), "{cmd}");
    }
}

#[test]
fn output_paths() {
    for (cmd, expected) in [
        ("wget https://e/a", vec!["a"]),
        ("curl -fsSLO https://e/a", vec!["a"]),
        ("curl --remote-name https://e/a", vec!["a"]),
        ("curl https://e/aO", vec![]),
        ("curl --url=https://e/aO", vec![]),
        ("curl -s https://e/a", vec![]),
        ("curl --output b https://e/a", vec!["b"]),
        ("curl --output-dir dir https://e/a", vec![]),
        ("wget -O b https://e/a", vec!["b"]),
        ("wget -qO- https://e/a", vec![]),
        ("curl -Habc:foo https://e/a", vec![]),
    ] {
        assert_eq!(command(cmd)[0].destinations(), expected, "{cmd}");
    }
}

#[test]
fn transfer_addresses() {
    for cmd in [
        "curl --url=https://e/a",
        "curl https://e/a -H header",
        "wget -O out https://e/a",
        "curl -H header https://e/a",
    ] {
        assert_eq!(
            command(cmd)[0].output_url.as_deref(),
            Some("https://e/a"),
            "{cmd}"
        );
    }
}

#[test]
fn python_modules_are_not_script_paths() {
    assert_eq!(command("python -m json.tool")[0].interpreter_file(), None);
    assert_eq!(
        command("python -I app.py")[0].interpreter_file(),
        Some("app.py")
    );
}

#[test]
fn redirected_input_is_a_single_file() {
    let mut scan = Scan::new(&FIXTURE, 65536);
    for cmd in [
        "curl x > a; bash <<EOF < a\ntrue\nEOF",
        "curl x > a; bash < a < b",
    ] {
        assert!(scan.check(cmd, Path::new("/"), 0, false).is_some(), "{cmd}");
    }
}

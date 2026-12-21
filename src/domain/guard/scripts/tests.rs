use super::{
    LIMIT, bounded,
    output::{render, unescape},
};
#[test]
fn heredoc_limits() {
    let marker = "m".repeat(256);
    let safe = format!("cat <<{marker}\nx\n");
    assert_eq!(bounded(&safe), safe);
    for op in ["<<", "<<-", "<< '", "<<\""] {
        let text = format!("cat {op}{marker}m\nx\n");
        assert_eq!(bounded(&text), "cat ");
    }
    let text = "cat <<EOF\n".repeat(70);
    assert_eq!(bounded(&text).matches("<<").count(), 64);
}
#[test]
fn echo_and_printf_escapes() {
    let input = r"\a\b\e\E\f\n\r\t\v\\\x41\u0042\U00000043\104\0";
    assert_eq!(
        unescape(input, false),
        "\x07\x08\x1b\x1b\x0c\n\r\t\x0b\\ABCD"
    );
    assert_eq!(unescape(r#"\'\"\?"#, true), "'\"?");
    assert_eq!(unescape(r#"\'\"\?"#, false), r#"\'\"\?"#);
}
#[test]
fn printf_bounds() {
    assert!(render(&"x".repeat(LIMIT), &[], true).1);
    assert_eq!(render("%%", &[], true), ("%".into(), true));
    assert_eq!(
        render("%2$s%1$s", &["a".into(), "b".into()], true).0,
        "baba"
    );
    let text = render(&"%1$s".repeat(10000), &["x".repeat(60000)], true).0;
    assert!(text.len() > LIMIT && text.len() <= 120_000);
}
#[test]
fn printf_flags_and_integer_formats() {
    assert_eq!(render("%d", &["-0x2a".into()], true).0, "-42");
    let args = ["65", "0x2a", "9", "'A", "-1.0"].map(str::to_owned);
    assert_eq!(render("%d %X %o %u %i", &args, true).0, "65 2A 11 65 -1");
    let args = ["abc", "def", "ghi"].map(str::to_owned);
    assert_eq!(render("%-5.2s%4s%c", &args, true).0, "ab  defg");
    assert!(!render("%! %s", &args, true).1);
    assert!(!render("%s %!", &args, true).1);
}

#[test]
fn formatting_boundaries() {
    let full = "a".repeat(LIMIT);
    assert_eq!(
        render("%s!", std::slice::from_ref(&full), true).0,
        format!("{full}!")
    );
    let args = [full.clone(), "b".into(), "c".into()];
    assert_eq!(render("%s", &args, true).0, format!("{full}b"));
    assert_eq!(render("%s%s", &args, true).0, format!("{full}b"));
    assert_eq!(
        render("%s", &[format!("{full}a"), "b".into()], true).0,
        format!("{full}a")
    );
    assert_eq!(unescape(r"\x\u\U", true), r"\x\u\U");
    assert_eq!(
        render("%*.*s", &["2".into(), "3".into(), "abc".into()], true),
        ("abc".into(), false)
    );
    assert_eq!(
        render("%q %s %x", &["a b".into(), "ok".into(), "31".into()], true),
        ("'a b' ok 1f".into(), true)
    );
    let stage = super::shell::command("printf -v dest -- '%s%s' a b");
    assert_eq!(super::printed(&stage[0]).unwrap()[1], "ab");
}
#[test]
fn exact_budget() {
    let mut scan = super::Scan {
        facts: &crate::domain::guard::tests::FIXTURE,
        left: 4,
    };
    let program = super::Program {
        source: super::Source::Inline,
        readings: vec!["true".into()],
        overflow: None,
    };
    assert!(
        scan.inspect(
            &program,
            std::path::Path::new("/"),
            0,
            &mut super::Visits::new()
        )
        .is_none()
    );
    assert_eq!(scan.left, 0);
}

#[test]
fn continued_commands_check_the_prefix_and_tail() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let dir = std::path::Path::new("/");
    for cmd in ["p\\\n kill -f vite; echo 'hello", "echo 'a\\\nb"] {
        assert!(denial(&FIXTURE, cmd, dir).is_some(), "{cmd}");
    }
    assert!(denial(&FIXTURE, "ec\\\nho 'hello", dir).is_none());
}

#[test]
fn top_level_script_rewrites_are_checked() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let dir = std::path::Path::new("/fixture/scripts");
    let cmd = r#"echo true > a.sh; bash a.sh; echo "echo 'x;" > a.sh; bash a.sh"#;
    let reason = denial(&FIXTURE, cmd, dir);
    assert_eq!(reason.as_deref(), Some(super::super::TOKEN_ERROR));
}

#[test]
fn repeated_nested_file_counts_once() {
    let mut scan = super::Scan {
        facts: &crate::domain::guard::tests::FIXTURE,
        left: 4,
    };
    let program = super::Program {
        source: super::Source::File {
            key: "/file".into(),
            operand: "file".into(),
        },
        readings: vec!["true".into()],
        overflow: None,
    };
    let mut visits = super::Visits::new();
    let dir = std::path::Path::new("/");
    assert_eq!(scan.inspect(&program, dir, 0, &mut visits), None);
    assert!(visits.is_empty());
    scan.left = 4;
    for _ in 0..2 {
        assert_eq!(scan.inspect(&program, dir, 2, &mut visits), None);
    }
    assert_eq!(visits.len(), 1);
}

#[test]
fn unreadable_scripts_deny() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let dir = std::path::Path::new("/fixture/scripts");
    for cmd in [
        "bash < bin.sh",
        "echo ok >> bin.sh; bash bin.sh",
        "cat bin.sh | bash",
        "cat late.sh | sh",
        "bash late.sh",
        "source fifo.sh",
    ] {
        assert!(denial(&FIXTURE, cmd, dir).is_some(), "{cmd}");
    }
    assert!(denial(&FIXTURE, "echo ok >> bin.sh", dir).is_none());
    let body = format!("sh -c '{}'", "cat <<EOF\n".repeat(65));
    assert_eq!(
        denial(&FIXTURE, &body, dir).as_deref(),
        Some("Here document exceeds the shell scan limit.")
    );
}

#[test]
fn script_size_boundary() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let dir = std::path::Path::new("/fixture/scripts");
    let full = "a".repeat(LIMIT);
    let exact = format!("echo {full} > a; bash a");
    assert_eq!(denial(&FIXTURE, &exact, dir), None);
    let cat = format!("echo {full} > a; echo b > b; cat a b | sh");
    assert_eq!(
        denial(&FIXTURE, &cat, dir).as_deref(),
        Some(super::SCRIPT_TOO_LARGE)
    );
}

#[test]
fn cat_stops_at_the_first_oversized_file() {
    use crate::domain::guard::tests::{FIXTURE, denial};
    let dir = std::path::Path::new("/fixture/scripts");
    assert_eq!(
        denial(&FIXTURE, "cat late.sh bin.sh | sh", dir).as_deref(),
        Some(super::SCRIPT_TOO_LARGE)
    );
}

#[test]
fn written_scripts_count_towards_nesting() {
    use crate::domain::guard::{NESTING, tests::FIXTURE};
    let mut scan = super::Scan {
        facts: &FIXTURE,
        left: LIMIT,
    };
    let dir = std::path::Path::new("/");
    let script = ["true".to_owned()];
    assert_eq!(scan.check_written(&script, dir, (7, false)), None);
    let reason = scan.check_written(&script, dir, (8, false));
    assert_eq!(reason.as_deref(), Some(NESTING));
}

use super::{tests::FIXTURE, *};

fn check(cmd: &str, depth: u8) -> Denial {
    Scan::new(&FIXTURE, 512 * 1024).check(cmd, Path::new("/fixture/isolated"), depth, false)
}

#[test]
fn recursion_limits() {
    let limit = "Shell command nesting exceeds the scan limit.";
    assert_eq!(
        check("echo $(git push origin main)", 8).as_deref(),
        Some(limit)
    );
    assert!(check("echo $(git push origin main)", 7).is_some());
    assert_eq!(check("pkill x", 8).as_deref(), Some(BROAD_KILL));
    assert_eq!(check("pkill x", 9).as_deref(), Some(limit));
    assert_eq!(
        check("herdr pane run p 'pkill x'", 8).as_deref(),
        Some(limit)
    );
    assert!(check("herdr pane run p 'pkill x'", 7).is_some());
    assert!(check("sh -c 'eval pi'", 2).is_none());
    assert!(check("sh -c 'eval pi'", 1).is_some());
}
#[test]
fn printed_pane_depth() {
    let pane = "herdr pane run p '$(echo eval pi)'";
    assert!(check(pane, 2).is_none());
    assert!(check(pane, 1).is_some());
}

#[test]
fn pane_limit() {
    let command = format!("herdr pane run p '$(echo {})'", "a".repeat(65536));
    assert!(check(&command, 0).is_none());
    assert_eq!(
        check(&command.replace("a)", "aa)"), 0).as_deref(),
        Some(reasons::PANE_TOO_LARGE)
    );
}

#[test]
fn options_with_values() {
    for (cmd, want) in [
        ("herdr agent start name --kind codex --yolo", None),
        ("git commit -F /fixture/exact-message", None),
        (
            "herdr agent start name --kind codex -- --yolo",
            Some(reasons::CODEX),
        ),
        (
            "herdr agent start name --kind codex -- --model --yolo",
            None,
        ),
        ("git --git-dir x push origin main", Some(reasons::PUSH)),
        ("git push --repo origin --repo foo.wiki.git main", None),
        ("git push --receive-pack prog foo.wiki.git main", None),
    ] {
        assert_eq!(check(cmd, 0).as_deref(), want, "{cmd}");
    }
}
#[test]
fn command_flags() {
    for (cmd, want) in [
        ("pgrep --full worker | xargs kill", Some(BROAD_KILL)),
        ("pgrep worker | xargs kill", None),
        ("git push -o arg remote.wiki main", None),
        (
            "git push --repo remote.wiki --repo origin main",
            Some(reasons::PUSH),
        ),
        ("fd --extension txt /", None),
        ("rg --files /", Some(SEARCH_ROOT)),
        ("fd --files /", None),
        (
            "herdr agent start name --kind pi -- --cd x",
            Some(reasons::PI),
        ),
        ("herdr agent start name --kind codex -- --cd x", None),
        (
            "python --unknown github_write.py",
            Some(reasons::GITHUB_WRITE_OPTION),
        ),
        (
            "python --check-hash-based-pycs always github_write.py pr create --body 'Generated with Codex'",
            Some(reasons::ATTR),
        ),
    ] {
        assert_eq!(check(cmd, 0).as_deref(), want, "{cmd}");
    }
}
#[test]
fn process_depth() {
    for (cmd, want) in [
        ("kill $(echo $(pgrep -f worker))", false),
        ("sh -c 'eval kill -9 -1'", false),
        ("pgrep -f worker | sh -c 'xargs sh -c kill'", false),
        ("kill $(pgrep -f worker)", true),
    ] {
        assert_eq!(processes::broad(&shell::command(cmd), 2), want, "{cmd}");
    }
}

#[test]
fn printed_input_counts_as_one_level() {
    let stages = shell::command(r#"bash <<< "$(echo 'kill $(pgrep -f worker)')""#);
    assert!(processes::broad(&stages, 1));
    assert!(!processes::broad(&stages, 2));
}

#[test]
fn replacements_share_a_512_kib_budget() {
    let data = "x".repeat(65536);
    let input = format!("echo {data} | xargs -IX echo XXXX");
    let exact = format!("{input}; {input}");
    assert!(check(&exact, 0).is_none());
    assert!(check(&format!("{exact}; echo y | xargs -IX echo X"), 0).is_some());
}

#[test]
fn unknown_interpreter_flag() {
    assert_eq!(
        check("python -Z value github_write.py", 0).as_deref(),
        Some(reasons::GITHUB_WRITE_OPTION)
    );
}

#[test]
fn strict_lookup() {
    let mut scan = Scan::new(&FIXTURE, 512 * 1024);
    assert!(
        scan.check("command -v pi", Path::new("/"), 0, true)
            .is_some()
    );
}

#[test]
fn excessive_nesting_is_denied() {
    let parameter = format!("echo {}$(kill -9 -1){}", "${x:-".repeat(32), "}".repeat(32));
    let commands = format!("{}kill -9 -1{}", "echo $(".repeat(12), ")".repeat(12));
    assert!(check(&parameter, 0).is_some());
    assert!(check(&commands, 0).is_some());
    assert_eq!(
        check(&format!("echo '{commands}' | sh"), 0).as_deref(),
        Some(NESTING)
    );
    assert!(check("sh -c 'echo $(echo $(echo $(date)))'", 0).is_none());
    assert_eq!(
        check("echo 'echo $(echo $(echo $(echo $(date))))' | sh", 0).as_deref(),
        Some(NESTING)
    );
}

#[test]
fn unparsed_commands_are_denied() {
    for cmd in [
        "cat << ",
        "echo ${",
        "echo $'unfinished",
        "echo \\",
        "echo $(echo $(unfinished",
        "sh -c 'cat << '",
        "echo 'cat << ' | sh",
    ] {
        assert_eq!(
            check(cmd, 0).as_deref(),
            Some("Cannot tokenize the shell command safely. Simplify it and retry."),
            "{cmd}"
        );
    }
}

#[test]
fn inline_limit_checks_pending_expansions() {
    assert!(check("sh -c 'echo $(date)'", 2).is_none());
    assert_eq!(check("sh -c 'echo $(date)'", 3).as_deref(), Some(NESTING));
    assert_eq!(check("sh -c 'eval echo'", 3).as_deref(), Some(NESTING));
    assert!(check("sh -c 'echo hi'", 3).is_none());
}

#[test]
fn native_github_wrapper_observes_message_policy() {
    assert!(
        check(
            "orch github write pr create --body 'Generated with Codex'",
            0
        )
        .is_some()
    );
    assert!(
        check(
            "orch github write pr comment --body 'Generated with Codex'",
            0
        )
        .is_none()
    );
}

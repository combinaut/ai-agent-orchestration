use super::{tests::FIXTURE, *};
#[test]
fn continued_attribution() {
    for cmd in [
        "git commit \\\n -m fix \\\n -m 'Co-Authored-By: Claude'",
        "gh pr create \\\n --title t \\\n --body 'Generated with Claude Code'",
    ] {
        assert_eq!(
            evaluate(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(reasons::ATTR)
        );
    }
}
#[test]
fn incomplete_tail() {
    for cmd in ["kill -9 -1\necho '", "pgrep -f vite | xargs kill '"] {
        assert_eq!(
            evaluate(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(BROAD_KILL)
        );
    }
}
#[test]
fn quoted_nested_kill() {
    assert_eq!(
        evaluate(
            &FIXTURE,
            r#"echo "a $(kill $(pgrep -f vite)) b""#,
            Path::new("/")
        )
        .as_deref(),
        Some(BROAD_KILL)
    );
}
#[test]
fn pending_policy_cases() {
    for cmd in [
        "echo $(pgrep -f vite | xargs kill",
        "cat <<'EOF' | sh\nkill -9 -1\nEOF",
        "cat <<EOF\n$(kill $(pgrep -f vite))\nEOF",
        r#"echo "$(pkill -f vite)""#,
        r"y=`kill \`pgrep -f vite\``",
        r"$'\x67it' push origin main",
    ] {
        assert_eq!(
            evaluate(&FIXTURE, cmd, Path::new("/fixture/isolated")),
            None,
            "{cmd}"
        );
    }
}

#[test]
fn direct_substitutions_and_control_flow() {
    for cmd in [
        "echo $(echo $(git push origin main))",
        "echo $(git push origin main",
        "git push origin main; echo '",
    ] {
        assert_eq!(
            evaluate(&FIXTURE, cmd, Path::new("/fixture/isolated")).as_deref(),
            Some(reasons::PUSH),
            "{cmd}"
        );
    }
    for cmd in ["echo \"$(find / -name x)\"", "echo `rg foo ~`"] {
        assert_eq!(
            evaluate(&FIXTURE, cmd, Path::new("/fixture/isolated")).as_deref(),
            Some(SEARCH_ROOT)
        );
    }
}

#[test]
fn document_and_descriptor() {
    let parsed = shell::parse("cat 3<side <<-EOF\n\tbody\n\tEOF").unwrap();
    assert_eq!(parsed[0].doc.as_deref(), Some("body\n"));
    assert_eq!(parsed[0].redirects, [("fd".into(), "side".into())]);
    assert_eq!(parsed[0].words(), ["cat"]);
}

#[test]
fn subshell_restores_directory() {
    let mut dirs = directories::Directories::new(Path::new("/fixture/isolated"));
    for stage in shell::command("(cd /fixture/home)") {
        dirs.advance(&FIXTURE, &stage);
    }
    assert_eq!(dirs.current, [Path::new("/fixture/isolated")]);
}

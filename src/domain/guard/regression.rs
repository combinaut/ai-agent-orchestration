use super::{
    tests::{FIXTURE, denial},
    *,
};
#[test]
fn continued_attribution() {
    for cmd in [
        "git commit \\\n -m fix \\\n -m 'Co-Authored-By: Claude'",
        "gh pr create \\\n --title t \\\n --body 'Generated with Claude Code'",
    ] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(reasons::ATTR)
        );
    }
}
#[test]
fn incomplete_tail() {
    for cmd in ["kill -9 -1\necho '", "pgrep -f vite | xargs kill '"] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(BROAD_KILL)
        );
    }
}
#[test]
fn quoted_nested_kill() {
    assert_eq!(
        denial(
            &FIXTURE,
            r#"echo "a $(kill $(pgrep -f vite)) b""#,
            Path::new("/")
        )
        .as_deref(),
        Some(BROAD_KILL)
    );
}
#[test]
fn incomplete_substitution() {
    let cmd = "echo $(pgrep -f vite | xargs kill";
    assert_eq!(
        denial(&FIXTURE, cmd, Path::new("/fixture/isolated")).as_deref(),
        Some(BROAD_KILL)
    );
}

#[test]
fn direct_substitutions_and_control_flow() {
    for cmd in [
        "echo $(echo $(git push origin main))",
        "echo $(git push origin main",
        "git push origin main; echo '",
    ] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/fixture/isolated")).as_deref(),
            Some(reasons::PUSH),
            "{cmd}"
        );
    }
    for cmd in ["echo \"$(find / -name x)\"", "echo `rg foo ~`"] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/fixture/isolated")).as_deref(),
            Some(SEARCH_ROOT)
        );
    }
}

#[test]
fn document_and_descriptor() {
    let parsed = shell::parse("cat 3<side <<-EOF\n\tbody\n\tEOF").unwrap();
    assert_eq!(
        parsed[0].doc.as_ref().map(|doc| doc.body.as_str()),
        Some("body\n")
    );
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

#[test]
fn malformed_arguments() {
    for cmd in [
        "echo 'Generated with Claude Code",
        "git commit -m 'fix",
        "ruby github_write.py pr create --body 'Generated with Codex'",
    ] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/fixture/isolated")),
            None,
            "{cmd}"
        );
    }
    for cmd in [
        "kill -9 -1; echo '",
        "kill -9 -1 && echo \"x",
        "kill -9 -1\necho ${",
        r#"x="$(kill $(pgrep -f vite))""#,
    ] {
        assert_eq!(
            denial(&FIXTURE, cmd, Path::new("/")).as_deref(),
            Some(BROAD_KILL),
            "{cmd}"
        );
    }
    assert_eq!(
        denial(
            &FIXTURE,
            "git push origin main $(date",
            Path::new("/fixture/isolated")
        )
        .as_deref(),
        Some(reasons::PUSH)
    );
}

#[test]
fn descriptors_bind_only_when_adjacent() {
    let stages = shell::command("cat 2 <a {fd}<b {x<c y}>d 0<e 4>f");
    assert_eq!(stages[0].words(), ["cat", "2", "{x", "y}"]);
    let ops: Vec<_> = stages[0]
        .redirects
        .iter()
        .map(|(op, _)| op.as_str())
        .collect();
    assert_eq!(ops, ["<", "fd", "<", ">", "<", ">"]);
}
#[test]
fn recovered_tail() {
    for input in ["echo '", "echo \""] {
        let parsed = shell::command(input);
        assert!(parsed[0].end == shell::End::Incomplete);
        assert_eq!(parsed[0].words(), ["echo", ""]);
    }
    let open = shell::command("echo $(kill -9 -1");
    assert_eq!(open[0].subs, ["kill -9 -1"]);
    let backtick = shell::command("echo `date");
    assert_eq!(backtick[0].subs, ["date"]);
    let document = shell::command("bash <<EOF\nkill -9 -1");
    assert_eq!(
        document[0].doc.as_ref().map(|doc| doc.body.as_str()),
        Some("kill -9 -1\n")
    );
    let malformed = shell::command("pgrep -f vite | xargs kill; echo ${");
    assert_eq!(malformed[0].name(), "pgrep");
    assert_eq!(malformed[1].name(), "kill");
}
#[test]
fn operator_boundaries() {
    use shell::End;
    let parsed = shell::command("(a && b || c | d |& e)");
    let ends = parsed.iter().map(|s| s.end).collect::<Vec<_>>();
    assert!(
        ends == [
            End::Open,
            End::And,
            End::Or,
            End::Pipe,
            End::PipeBoth,
            End::Close,
            End::List
        ]
    );
}

#[test]
fn shell_readings_cover_redirects_and_continuations() {
    let cwd = Path::new("/fixture/isolated");
    for cmd in [
        "true &>/dev/null git push origin main",
        "true &>>log git push origin main",
        "git &>log push origin main",
        "git\\\n push origin main",
        "true \\\\\ngit push origin main",
        "true # \\\ngit push origin main",
        "herdr pane run p 'true \\\\\ngit push origin main'",
        "bash -c \"pkill\\\n -f vite\"",
        "echo $(echo a \\\\\npi)",
        "true <<<x\np\\\ni",
    ] {
        assert!(denial(&FIXTURE, cmd, cwd).is_some(), "{cmd:?}");
    }
    for cmd in [
        "npm test &>/tmp/out.txt",
        "true \\\ngit push origin main",
        "command -v pi &>/dev/null",
        "echo '&>log git push origin main'",
    ] {
        assert_eq!(denial(&FIXTURE, cmd, cwd), None, "{cmd:?}");
    }
}

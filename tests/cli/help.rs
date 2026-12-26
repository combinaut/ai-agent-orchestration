use super::isolated;

fn help_text(args: &[&str]) -> String {
    let out = isolated(None).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn help_includes_descriptions_and_scoped_flags() {
    let top = help_text(&["--help"]);
    for cmd in ["update", "guard", "reviews", "gate", "sweep"] {
        let line = top
            .lines()
            .find(|l| l.trim_start().starts_with(cmd))
            .unwrap_or_else(|| panic!("missing {cmd} in top help:\n{top}"));
        assert_ne!(line.trim_start().strip_prefix(cmd).unwrap().trim(), "");
    }
    let dispatch = help_text(&["reviews", "dispatch", "--help"]);
    assert!(!dispatch.contains("[ARGS]") && dispatch.contains("<URL>"));
    assert!(!dispatch.contains("--interval") && !dispatch.contains("--actionable"));
    let list = help_text(&["reviews", "list", "--help"]);
    assert!(!list.contains("--interval") && list.contains("--actionable"));
    assert!(!help_text(&["quota", "--help"]).contains("--popup"));
    assert!(help_text(&["todo", "--help"]).contains("Open the to-do popup in Herdr"));
    assert!(help_text(&["uninstall", "--help"]).contains("--restore-legacy"));
}

#[test]
fn gate_and_slot_help_describe_their_scope() {
    let gate = help_text(&["gate", "check", "--help"]);
    assert!(gate.contains("independent review, the finalize sweep and PR defense"));
    let slot = help_text(&["slot", "--help"]);
    assert!(slot.contains("shared slots for heavy jobs"));
}

#[test]
fn subcommand_help_lists_options_and_defaults() {
    for (args, needle) in [
        (&["gate", "--help"][..], "check"),
        (&["gate", "record-author", "--help"], "herdr session"),
        (&["legacy", "map", "--help"], "local git clone directory"),
        (
            &["sweep", "run", "--help"],
            "maximum simultaneous reviewers",
        ),
        (&["sweep", "record", "gate", "--help"], "published sweep"),
        (&["worker", "close", "--help"], "worker report"),
        (&["architect", "start", "--help"], "working directory"),
        (&["pane", "title", "--help"], "new terminal title"),
        (
            &["setup", "register-pr-tabs-host", "--help"],
            "native host launcher",
        ),
        (&["usage", "--help"], "usage: orch usage"),
        (&["github", "write", "--help"], "usage: orch github write"),
        (&["github", "poll", "--help"], "graphql queries"),
        (&["signal", "--help"], "heartbeat"),
        (&["signal", "answer", "--help"], "architect"),
        (&["worker", "start", "--help"], "smart-reviewer"),
        (&["read-alerts", "--help"], "--state-dir"),
        (&["legacy", "scan", "--help"], "pull request"),
        (&["usage", "--help"], "--popup"),
        (&["usage", "--help"], "--open-popup"),
        (&["watch", "--help"], "update"),
    ] {
        let text = help_text(args);
        assert!(
            text.to_ascii_lowercase().contains(needle),
            "{args:?}:\n{text}"
        );
    }
}

use super::*;
fn target() -> Vec<String> {
    [
        "https://github.com/a/b/pull/7",
        "7",
        "title",
        "author",
        &"a".repeat(40),
        "review",
        "rev7",
        "/tmp",
        "A/B",
        "up",
    ]
    .map(str::to_owned)
    .into()
}
#[test]
fn dispatch_rejects_each_invalid_argument() {
    let mut args = target();
    for (i, bad) in [
        (0, "bad"),
        (1, "8"),
        (4, "abc"),
        (5, "other"),
        (6, "bad/name"),
        (8, "a/c"),
        (9, "middle"),
    ] {
        args[i] = bad.into();
        assert!(Task::parse(&args).is_err(), "{bad}");
        args = target();
    }
    assert_eq!(Task::parse(&args[..9]).unwrap().direction, "right");
    assert!(Task::parse(&args[..8]).is_err());
}
#[test]
fn prompts_distinguish_rechecks_and_published_sweeps() {
    let mut args = target();
    let task = Task::parse(&args).unwrap();
    let text = task
        .prompt("origin", &Sweep::Disabled, "extra", "rules", true)
        .unwrap();
    assert!(text.contains("Sweep checks are disabled"));
    assert!(text.contains(&format!("Head SHA: {}", args[4])));
    assert!(!text.contains("unchanged head"));
    let clause = ", and end the body and every inline comment with *(Generated using Codex)* on its own line";
    assert!(text.contains(&format!("when there are no inline findings{clause}.")));
    let without_trailer = task
        .prompt("origin", &Sweep::Disabled, "extra", "rules", false)
        .unwrap();
    assert_eq!(without_trailer, text.replacen(clause, "", 1));
    args[5] = "re-request".into();
    let sweep = Sweep::Published("link#issuecomment-42".into(), "3".into(), "a".repeat(64));
    let text = Task::parse(&args)
        .unwrap()
        .prompt("origin", &sweep, "extra", "rules", true)
        .unwrap();
    for part in [
        "unchanged head",
        "Sweep dispute 42/",
        "open fixes: 3",
        "review-rev7",
        "origin/<base branch>",
        "extra",
        "grep.rules",
        "Mode: re-request",
    ] {
        assert!(text.contains(part), "{part}");
    }
}
#[test]
fn fork_names_and_branch_are_nonempty_and_safe() {
    assert!(fork("o-r.g", "a_1-b.c", "main"));
    for (owner, repo, branch) in [
        ("", "b", "x"),
        ("-a", "b", "x"),
        ("a/", "b", "x"),
        ("a", "a/b", "x"),
        ("a", ".", "x"),
        ("a", "b", ""),
    ] {
        assert!(!fork(owner, repo, branch));
    }
}

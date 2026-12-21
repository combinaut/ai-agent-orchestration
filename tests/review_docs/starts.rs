use super::{contains, files, read};
#[test]
fn mcp() {
    contains(
        "config/orchestration.toml.example",
        r#"claude = ["haiku", "sonnet", "opus", "fable"]"#,
    );
    contains(
        "skills/architect/references/dispatch.md",
        "--model <model> <effort flag> --strict-mcp-config --resume",
    );
    contains(
        "skills/architect/references/worker-recycle.md",
        "--model <model> <effort flag> --strict-mcp-config`",
    );
    contains(
        "skills/architect/references/dispatch.md",
        "a Claude worker start adds `--strict-mcp-config`",
    );
    assert!(files("skills/coordinate").all(|s| !s.contains("--strict-mcp-config")));
}
#[test]
fn effort() {
    contains(
        "skills/coordinate/references/recycle.md",
        "$ORCH_ARCHITECT_MODEL <effort flag>` (`<effort flag>` from `ORCH_ARCHITECT_EFFORT`)",
    );
    contains(
        "skills/coordinate/references/recycle.md",
        r#"$ORCH_COORDINATOR_MODEL <effort flag> --remote-control "Coordinator"` (`<effort flag>` from `ORCH_COORDINATOR_EFFORT`)"#,
    );
    contains(
        "skills/architect/references/dispatch.md",
        "`<effort flag>` after the model: worker `ORCH_WORKER_EFFORT`, reviewer `ORCH_REVIEWER_EFFORT`;",
    );
    contains(
        "skills/architect/SKILL.md",
        "with `<effort flag>` (architect: `ORCH_ARCHITECT_EFFORT`)",
    );
    contains(
        "skills/architect/references/dispatch.md",
        "nothing when the value is empty, so the saved level or the model default applies",
    );
    for file in ["skills/architect/SKILL.md", "skills/coordinate/SKILL.md"] {
        contains(
            file,
            "empty means no `--effort`: the level saved in `~/.claude/settings.json` or the model default applies",
        );
    }
    for file in ["skills/architect/SKILL.md", "skills/coordinate/SKILL.md"] {
        contains(
            file,
            "`<effort flag>` is `--effort <value>` with the value `orch-settings` prints for that role's `ORCH_…_EFFORT` (or the per-dispatch level), and nothing at all when it prints empty; the `ORCH_…` variables are not set in your shell, so write the value in",
        );
    }
    effort_commands();
}
fn effort_commands() {
    assert_eq!(
        regex::Regex::new(r"`herdr agent start [^`(]*<effort flag>[^`(]*`")
            .unwrap()
            .find_iter(&read("skills/coordinate/references/recycle.md"))
            .count(),
        2
    );
    assert!(files("skills").all(|s| !s.lines().any(|l| l.contains("${ORCH_") && l.contains(":+"))));
}
#[test]
fn pane_titles() {
    contains(
        "skills/coordinate/references/recycle.md",
        r#"herdr tab create --workspace <workspace> --label "<tab>" --env "CLAUDE_CODE_SESSION_NAME=<architect name>" --env CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1 --no-focus"#,
    );
    contains(
        "skills/coordinate/references/recycle.md",
        r#"herdr pane split <old pane> --direction down --env "CLAUDE_CODE_SESSION_NAME=<architect name>" --env CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1 --no-focus"#,
    );
    contains(
        "skills/coordinate/references/recycle.md",
        r#"herdr tab create --workspace "$HERDR_WORKSPACE_ID" --label Coordinator --env "CLAUDE_CODE_SESSION_NAME=Coordinator" --env CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1 --no-focus"#,
    );
    contains(
        "skills/coordinate/references/recycle.md",
        r#"orch-pane-title <pane> "<architect name>""#,
    );
    contains(
        "skills/coordinate/references/recycle.md",
        "orch-pane-title <pane> Coordinator",
    );
    assert!(
        !regex::Regex::new(r"--name[\s=]")
            .unwrap()
            .is_match(&read("skills/coordinate/references/recycle.md"))
    );
}
#[test]
fn deny_edits() {
    contains(
        "skills/architect/references/dispatch.md",
        r#"A Claude reviewer start is a worker start with the deny last: `... -- --model <model> <effort flag> --strict-mcp-config --disallowedTools "Edit(./**)" NotebookEdit`"#,
    );
}
#[test]
fn template_link() {
    contains(
        "skills/architect/references/acceptance-gate.md",
        "Brief the reviewer with [reviewer.md](reviewer.md)",
    );
}
#[test]
fn findings_header() {
    contains(
        "skills/architect/references/reviewer.md",
        "| claim | file:line opened | verdict | evidence | rung | fix the author can apply |",
    );
}
#[test]
fn tripwire() {
    contains(
        "skills/architect/references/reviewer.md",
        "this is a tripwire, not a sandbox",
    );
}
#[test]
fn handoff() {
    contains(
        "skills/architect/references/worker-recycle.md",
        "- **Effort:** the `--effort` level of the first start, from the dispatch note (you cannot see your own level), or empty when the first start passed no `--effort`; the architect fills it in when the worker leaves it out.",
    );
    contains(
        "skills/architect/references/worker-recycle.md",
        "from the handoff's `Effort:` field, and nothing when that field is empty",
    );
}
#[test]
fn recycle() {
    for file in [
        "skills/architect/references/dispatch.md",
        "skills/architect/references/worker-recycle.md",
    ] {
        contains(file, "the same choice as the first start");
        contains(file, "needs an MCP tool");
    }
    contains(
        "skills/architect/SKILL.md",
        "providers.claude`: haiku, sonnet, opus, fable",
    );
    contains("README.md", "Haiku is a Claude tier");
    contains(
        "docs/contributing.md",
        "The macOS job times out after 40 minutes, the Ubuntu job after 25.",
    );
}
#[test]
fn portable() {
    let forbidden =
        regex::Regex::new("(?i)combinaut|sparkle|gpt-[0-9]|sleistner|/Users/|/private/tmp|31691")
            .unwrap();
    assert!(files("skills/review-prs").all(|s| !forbidden.is_match(&s)));
}
#[test]
fn suggestions() {
    for file in ["worker-recycle", "worker-close", "reviewer"] {
        contains(
            &format!("skills/architect/references/{file}.md"),
            "export CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=false",
        );
    }
    assert_eq!(
        read("skills/architect/references/dispatch.md")
            .matches("export CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION=false")
            .count(),
        2
    );
    assert!(
        files("skills/coordinate").all(|s| !s.contains("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION"))
    );
}

//! Review workflow documentation contracts.
use std::{fs, path::Path};
fn read(path: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}
fn contains(path: &str, needle: &str) {
    assert!(read(path).contains(needle), "{path} lacks {needle}");
}
fn files(path: &str) -> impl Iterator<Item = String> {
    walkdir::WalkDir::new(Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|e| fs::read_to_string(e.path()).ok())
}
#[test]
fn close_pane() {
    contains("skills/review-prs/SKILL.md", "orch pane close");
    assert!(files("skills/review-prs").all(|s| !s.contains("herdr pane close")));
}
#[test]
fn settings() {
    let text = read("skills/review-prs/SKILL.md");
    let section = text
        .split_once("## Settings")
        .unwrap()
        .1
        .split_once("## Arguments")
        .unwrap()
        .0;
    assert!(
        section.contains("orch-settings")
            && section.contains("~/.orch/settings.toml")
            && section.lines().any(|s| s.contains("models.codex_worker")
                && s.contains("only when `codex` is in `ORCH_PROVIDERS`"))
    );
}
#[test]
fn reviewer_fallback() {
    for file in [
        "skills/architect/SKILL.md",
        "skills/coordinate/SKILL.md",
        "skills/architect/references/dispatch.md",
    ] {
        contains(file, "no stronger allowed tier");
        contains(
            file,
            "a fresh pane of the strongest allowed tier that did not write the code",
        );
    }
    contains(
        "skills/architect/references/acceptance-gate.md",
        "for a Fable author or with no stronger allowed tier",
    );
}
#[test]
fn tiers() {
    for file in ["skills/architect/SKILL.md", "skills/coordinate/SKILL.md"] {
        contains(file, "only from `$ORCH_CLAUDE_TIERS`");
        contains(file, "one Codex model is enough");
    }
}
#[test]
fn routing() {
    for file in ["skills/architect/SKILL.md", "skills/coordinate/SKILL.md"] {
        contains(file, "lightest allowed tier");
        contains(file, "Haiku");
    }
    contains(
        "skills/architect/SKILL.md",
        "on Sonnet when the author was Haiku or Sonnet",
    );
    contains(
        "skills/architect/SKILL.md",
        "or when the Sonnet review finds a HIGH",
    );
    contains("skills/architect/SKILL.md", "claude-haiku-5-5");
}
#[test]
fn notifications() {
    contains("skills/architect/SKILL.md", "message nobody about a slot");
    contains("snippets/CLAUDE.md.snippet", "message nobody about a slot");
    for file in ["skills/architect/SKILL.md", "skills/coordinate/SKILL.md"] {
        contains(file, "a question, an order, or an action event only");
        contains(file, "no heartbeat");
    }
    contains("skills/coordinate/SKILL.md", "coordinator-fyi.log");
    contains("docs/architecture.md", "coordinator-fyi.log");
    let announced = regex::Regex::new("Announce (start|the end|when it ends)").unwrap();
    for file in [
        "skills/architect/SKILL.md",
        "skills/coordinate/SKILL.md",
        "snippets/CLAUDE.md.snippet",
        "docs/architecture.md",
    ] {
        assert!(!announced.is_match(&read(file)));
    }
}
#[test]
fn reviewer_choice() {
    contains(
        "skills/architect/SKILL.md",
        "An Opus author gets a fresh Opus pane",
    );
    for file in [
        "skills/architect/references/acceptance-gate.md",
        "skills/coordinate/SKILL.md",
        "skills/architect/references/dispatch.md",
    ] {
        contains(file, "a fresh Opus pane for an Opus author");
    }
    contains(
        "skills/coordinate/SKILL.md",
        "a fresh Sonnet pane for a Haiku or Sonnet author",
    );
    contains(
        "skills/coordinate/SKILL.md",
        "Haiku for mechanical, well-specified, low-risk work",
    );
    contains(
        "skills/architect/SKILL.md",
        "Haiku: lookups, read-only checks",
    );
    reviewer_examples();
}
fn reviewer_examples() {
    contains("docs/settings.md", "(models.md#independent-review)");
    contains(
        "docs/models.md",
        "a fresh reviewer uses the strongest allowed tier",
    );
    contains("docs/models.md", "HIGH finding from a Sonnet review");
    contains(
        "docs/settings.md",
        "agy adapter or watchers, follow the [architect’s escalation rules](../skills/architect/SKILL.md)",
    );
    contains(
        "docs/architecture.md",
        "agy adapter or watchers, or a HIGH finding",
    );
    contains(
        "skills/architect/references/dispatch.md",
        "left out when the brief needs an MCP tool",
    );
    assert!(
        !read("skills/architect/references/dispatch.md").contains("per SKILL.md's provider rule")
    );
    assert!(!read("skills/coordinate/SKILL.md").contains("tell that architect (no reply needed)"));
}
#[test]
fn advisor() {
    for file in [
        "skills/architect/references/brief.md",
        "skills/architect/references/dispatch.md",
        "skills/architect/references/worker-recycle.md",
    ] {
        contains(file, "advisor");
        contains(file, "uncached on the advisor model");
    }
}
#[path = "review_docs/starts.rs"]
mod starts;

#[test]
fn sweep_instructions() {
    let guide = read("docs/sweep-script.md");
    assert!(guide.contains("orch sweep run --pr"));
    assert!(
        guide
            .lines()
            .any(|s| s.starts_with("orch sweep check --record") && s.contains("--exact"))
    );
    assert!(
        read("skills/architect/references/acceptance-gate.md")
            .lines()
            .any(|s| s.starts_with("Item 9. **Finalize commands")
                && s.to_lowercase()
                    .contains("script records are checked in full"))
    );
    contains(
        "skills/architect/SKILL.md",
        "`/pr-defend` ran on the current head",
    );
}

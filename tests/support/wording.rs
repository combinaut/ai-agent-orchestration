use std::{fs, path::Path};
fn contains(path: &str, words: &[&str]) {
    let text = fs::read_to_string(path).unwrap();
    for word in words {
        assert!(text.contains(word), "{path}: {word}");
    }
}
#[test]
fn checkout_wording() {
    handoff_headings();
    contains(
        "skills/coordinate/SKILL.md",
        &[
            "orch repair-remote-control <pane>",
            "empty composer",
            "no open question",
        ],
    );
    contains(
        "skills/coordinate/references/recycle.md",
        &["orch initiative-check --handoff <path>"],
    );
    contains(
        "skills/finalize-sweep/SKILL.md",
        &["## Report-only mode", "max-slices=<n>"],
    );
    for path in ["docs/watchers.md", "skills/coordinate/SKILL.md"] {
        contains(
            path,
            &["HOST READFAIL", "HOST RECOVERED", "host HEARTBEAT STALE"],
        );
    }
    for path in [
        "skills/architect/references/worker-close.md",
        "skills/architect/SKILL.md",
        "docs/architecture.md",
    ] {
        contains(path, &["orch composer-state"]);
    }
}
fn handoff_headings() {
    contains(
        "skills/architect/references/handoff.md",
        &["Standing decisions", "Decisions log", "Rules that bit us"],
    );
    for path in [
        "docs/architecture.md",
        "skills/architect/SKILL.md",
        "skills/coordinate/references/recycle.md",
        "skills/coordinate/SKILL.md",
    ] {
        contains(path, &["Rules that bit us", "decisions_<initiative>.md"]);
    }
    for path in [
        "docs/architecture.md",
        "skills/architect/SKILL.md",
        "skills/architect/references/handoff.md",
    ] {
        assert!(
            !fs::read_to_string(path)
                .unwrap()
                .to_lowercase()
                .contains("standing user decisions"),
            "{path}"
        );
    }
}

#[test]
fn portable_skills() {
    let banned =
        regex::Regex::new(r"(?i)sparkle|combinaut|sleistner|stagehand|rubocop|mise run|\.ai/")
            .unwrap();
    for name in [
        "finalize-sweep",
        "finalize-change-footprint",
        "finalize-code-comments",
        "pr-defend",
    ] {
        portable(&Path::new("skills").join(name), &banned);
    }
}
fn portable(path: &Path, banned: &regex::Regex) {
    for entry in walkdir::WalkDir::new(path) {
        let p = entry.unwrap().into_path();
        if p.is_file() {
            assert!(
                !banned.is_match(&fs::read_to_string(&p).unwrap()),
                "{}",
                p.display()
            );
        }
    }
}

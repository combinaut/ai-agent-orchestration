use std::{fs, path::Path};
fn contains(path: &str, words: &[&str]) {
    let text = fs::read_to_string(path).unwrap();
    for word in words {
        assert!(text.contains(word), "{path}: {word}");
    }
}
#[test]
fn checkout_wording() {
    contains(
        "skills/architect/SKILL.md",
        &[
            "**`/pr-defend` ran on the current head**",
            "including any linked rules index",
            "(1) `initiative_<initiative>.md`, (2) `handoff_<initiative>.md`",
            "(5) `~/.claude/coordinator/notes.md`",
            "User decisions stand as given; any decision made by an architect, predecessor, or worker is a claim",
        ],
    );
    contains(
        "skills/architect/references/brief.md",
        &[
            "is not part of the default worker brief",
            "joins the running turn",
        ],
    );
    contains(
        "skills/architect/references/handoff.md",
        &[
            "Standing decisions: one line each — `decision · decided by (user + date + short quote, or architect) · why · how to re-check`.",
            "Decisions log: link to `decisions_<initiative>.md`",
            "When active decisions or rule links would push the handoff past ~12,000 characters, move the overflow into `decisions_<initiative>.md` (or a rules index) behind one compact link.",
            "Big picture changes since last handoff: <what changed in `initiative_<initiative>.md`, or none>",
            "Rules that bit us: one line per rule, each linking the feedback memory file (or doc) that holds it.",
        ],
    );
    coordinator_wording();
    docs_wording();
}
fn coordinator_wording() {
    contains(
        "skills/coordinate/references/recycle.md",
        &[
            "every file linked under 'Rules that bit us' before your first action",
            "decisions_<initiative>.md",
            "(1) `initiative_<initiative>.md` next to the handoff",
            "orch initiative-check --handoff <path>",
            "(5) `~/.claude/coordinator/notes.md`",
            "re-verify read-only any architect-made or worker-made decision",
            "including any linked rules index",
            "keep entries under a legacy 'Standing user decisions' heading as user decisions (the heading is their attribution), treat unclassified entries elsewhere without 'decided by' as claims unless they quote the user",
        ],
    );
    contains(
        "skills/coordinate/SKILL.md",
        &[
            "Rules that bit us",
            "decisions_<initiative>.md",
            "architect-made, predecessor-made, or worker-made decision",
        ],
    );
}
fn docs_wording() {
    contains(
        "docs/architecture.md",
        &[
            "standing decisions (",
            "When active decisions or rule links would push the handoff past ~12,000 characters, move the overflow into `decisions_<initiative>.md` (or a rules index) behind one compact link.",
            "including any linked rules index",
            "and `~/.claude/coordinator/notes.md`",
            "Rules that bit us",
        ],
    );
    contains(
        "docs/workers.md",
        &[
            "architect-made, predecessor-made, or worker-made decision",
            "notes the result",
        ],
    );
    contains(
        "skills/finalize-sweep/SKILL.md",
        &["## Report-only mode", "max-slices=<n>"],
    );
    host_and_handoff();
}
fn host_and_handoff() {
    for path in ["docs/watchers.md", "skills/coordinate/SKILL.md"] {
        contains(
            path,
            &[
                "HOST READFAIL",
                "HOST RECOVERED",
                "host HEARTBEAT STALE",
                "stop heavy jobs",
                "tell architects",
            ],
        );
    }
    for path in [
        "skills/architect/SKILL.md",
        "skills/architect/references/handoff.md",
        "docs/architecture.md",
    ] {
        assert!(
            !fs::read_to_string(path)
                .unwrap()
                .to_lowercase()
                .contains("standing user decisions")
        );
    }
    for path in [
        "skills/architect/references/worker-close.md",
        "skills/architect/SKILL.md",
        "skills/coordinate/SKILL.md",
        "docs/architecture.md",
    ] {
        contains(path, &["orch composer-state"]);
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

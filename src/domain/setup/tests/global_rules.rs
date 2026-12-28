use super::*;

#[test]
fn rule_repairs_include_linked_backups_and_writes() {
    for repair in [Repair::Claude, Repair::Codex] {
        let mut f = fixture();
        let file = if repair == Repair::Claude {
            f.layout.claude().join("CLAUDE.md")
        } else {
            f.layout.codex.join("AGENTS.md")
        };
        let target = PathBuf::from("/mine");
        f.entries.insert(
            file,
            Entry::Link {
                target: target.clone(),
                resolved: Some(target.clone()),
                content: Some("personal".into()),
            },
        );
        let actions = repair.plan(&mut f).unwrap();
        assert!(actions.contains(&Action::Backup(target.clone())));
        assert!(actions.contains(&Action::Write(target)));
    }
}

#[test]
fn markers_replace_only_the_managed_lines() {
    let mut f = fixture();
    let file = f.layout.claude().join("CLAUDE.md");
    for (old, expected) in [
        ("personal", "personal\nstart\nbody\nend\n"),
        ("start\nold\nend\n", "start\nbody\nend\n"),
        (
            "a start b\nstart\r\nold\r\nend\r\nend here",
            "a start b\nstart\nbody\nend\nend here",
        ),
    ] {
        f.entries.insert(file.clone(), Entry::File(old.into()));
        let rendered = documents(&f, &plan(&f)).unwrap();
        assert_eq!(rendered[&file], expected);
    }
    f.entries.insert(
        file.clone(),
        Entry::File("## Agent orchestration: architect, never worker".into()),
    );
    assert!(!plan(&f).contains(&Action::Write(file)));
    let hint = f.rule_notices().skipped.join(" ");
    for key in ["wrap once", "orchestration:start", "orchestration:end"] {
        assert!(hint.contains(key));
    }
}

#[test]
fn only_closed_top_level_paths_scope_rules() {
    let mut f = fixture();
    let rules = f.layout.claude().join("rules");
    for (name, text) in [
        ("indented", "---\n  description: d\n  paths: [src/**]\n---"),
        ("empty", "---\n---\npaths: x\n---"),
        ("nested", "---\nmeta:\n  paths: x\n---"),
        ("unclosed", "---\npaths: x"),
    ] {
        f.instructions.rules.insert(
            rules.join(format!("{name}.md")),
            format!("{text}\n{name}-body"),
        );
    }
    let files = documents(&f, &plan(&f)).unwrap();
    let agents = &files[&f.layout.codex.join("AGENTS.md")];
    for name in ["indented", "empty", "nested", "unclosed"] {
        let plugin = f.layout.plugin().join(format!("rules/claude-{name}.md"));
        assert_eq!(files.contains_key(&plugin), name != "indented");
        assert_eq!(agents.contains(&format!("{name}-body")), name != "indented");
    }
    assert_eq!(f.rule_notices().skipped.len(), 2);
}

#[test]
fn global_rules_refresh_surrounded_by_personal_text() {
    let mut f = fixture();
    let file = f.layout.codex.join("AGENTS.md");
    let target = PathBuf::from("/mine");
    f.entries.insert(
        file.clone(),
        Entry::Link {
            target: target.clone(),
            resolved: Some(target.clone()),
            content: Some("prefix\n".into()),
        },
    );
    let initial = documents(&f, &plan(&f)).unwrap();
    assert!(initial[&target].starts_with("prefix\n"));
    assert!(initial[&target].contains("start\nbody\nend"));
    f.entries.insert(
        file.clone(),
        Entry::File(format!("{}suffix", initial[&target])),
    );
    f.instructions.snippet = "start\nnew\nend\n".into();
    let next = documents(&f, &plan(&f)).unwrap();
    assert_eq!(
        next[&file],
        format!("{}suffix", initial[&target].replace("body", "new"))
    );
    f.entries.insert(
        file.clone(),
        Entry::File(format!("own\r{START}\rold\r{END}\r")),
    );
    assert!(!plan(&f).contains(&Action::Write(file)));
}

#[test]
fn agy_size_and_codex_conflicts() {
    let mut f = fixture();
    f.instructions
        .rules
        .insert("big.md".into(), "x".repeat(24001));
    let warnings = f.rule_notices().warnings;
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("24001 bytes"));
    for i in 1..=3 {
        f.instructions
            .rules
            .insert(format!("r{i}.md").into(), "x".repeat(20000));
    }
    assert!(f.rule_notices().warnings[1].contains("20000-token budget"));
    let file = f.layout.codex.join("AGENTS.md");
    let override_file = f.layout.codex.join("AGENTS.override.md");
    f.entries
        .insert(file.clone(), Entry::File(format!("{END}\n{START}\n")));
    f.entries.insert(override_file, Entry::File("mine".into()));
    assert!(!plan(&f).contains(&Action::Write(file.clone())));
    let notes = f.rule_notices();
    assert!(notes.skipped[0].contains("incomplete or ambiguous"));
    assert!(notes.warnings[0].contains("makes Codex ignore"));
    f.instructions.unsafe_rules.insert(file.clone());
    f.instructions.shared_claude = true;
    assert!(f.rule_notices().skipped[0].contains("is your CLAUDE.md"));
    assert!(!plan(&f).contains(&Action::Write(file)));
}

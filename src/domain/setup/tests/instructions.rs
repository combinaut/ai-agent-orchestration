use super::*;

#[test]
fn malformed_or_current_markers_are_preserved() {
    let mut f = fixture();
    let p = f.layout.claude().join("CLAUDE.md");
    for text in [
        "start\n",
        "end\nstart\n",
        "start\r\nbody\r\nend\r\n",
        "start\nstart\nend\n",
    ] {
        f.entries.insert(p.clone(), Entry::File(text.into()));
        assert!(!plan(&f).contains(&Action::Write(p.clone())));
    }
    f.entries.insert(
        p.clone(),
        Entry::File("before\nstart\nold\nend\nafter".into()),
    );
    assert!(plan(&f).contains(&Action::Write(p)));
}

#[test]
fn scoped_rules_stay_private() {
    let mut f = fixture();
    let rule = f.layout.claude().join("rules/demo.md");
    let dest = f.layout.plugin().join("rules/claude-demo.md");
    f.instructions
        .rules
        .insert(rule.clone(), "---\npaths: foo\n---\n".into());
    assert!(!plan(&f).contains(&Action::Write(dest.clone())));
    f.instructions
        .rules
        .insert(rule, "---\nmeta:\n  paths: foo\n---\n".into());
    assert!(plan(&f).contains(&Action::Write(dest)));
    f.instructions
        .unsafe_rules
        .insert(f.layout.codex.join("AGENTS.md"));
    assert!(!plan(&f).contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn personal_instructions_are_backed_up() {
    let mut f = fixture();
    let paths = [
        f.layout.claude().join("CLAUDE.md"),
        f.layout.codex.join("AGENTS.md"),
    ];
    for path in &paths {
        f.entries.insert(path.clone(), Entry::File("mine".into()));
    }
    let actions = plan(&f);
    for path in &paths {
        assert_protected(&actions, path);
    }
}

#[test]
fn unwrapped_architect_instructions_survive() {
    let mut f = fixture();
    let path = f.layout.claude().join("CLAUDE.md");
    f.entries.insert(
        path.clone(),
        Entry::File("## Agent orchestration: architect, never worker".into()),
    );
    assert!(!plan(&f).contains(&Action::Write(path)));
}

#[test]
fn embedded_marker_blocks_codex_write() {
    let mut f = fixture();
    f.instructions.rules.insert(
        f.layout.claude().join("rules/mine.md"),
        "<!-- orchestration-rules:end -->\n".into(),
    );
    assert!(!plan(&f).contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn agy_cleanup_keeps_personal_rules() {
    let mut f = fixture();
    let dir = f.layout.plugin().join("rules");
    let mine = dir.join("mine.md");
    let old = dir.join("claude-old.md");
    f.entries.insert(mine.clone(), Entry::File("mine".into()));
    f.entries.insert(old.clone(), Entry::File("old".into()));
    let actions = plan(&f);
    assert!(actions.contains(&Action::Remove(old)));
    assert!(!actions.contains(&Action::Remove(mine)));
}

#[test]
fn dangling_claude_creates_target_and_codex_copy() {
    let mut f = fixture();
    let target = PathBuf::from("/dot/CLAUDE.md");
    f.entries.insert(
        f.layout.claude().join("CLAUDE.md"),
        Entry::Link {
            target: target.clone(),
            resolved: None,
            content: None,
        },
    );
    let actions = plan(&f);
    assert!(actions.contains(&Action::Write(target)));
    assert!(actions.contains(&Action::Write(f.layout.codex.join("AGENTS.md"))));
}

#[test]
fn reformatted_agy_hook_is_replaced() {
    let mut f = fixture();
    let path = f.layout.plugin().join("hooks.json");
    let text=include_str!("../agy-hooks.json").replace("@COMMAND@", "ORCH_CONFIG=/home/me/.claude/orchestration.toml python3 -I -S ~/.claude/hooks/guard-bash-agy.py");
    f.entries.insert(path.clone(), Entry::File(text.clone()));
    assert!(!plan(&f).contains(&Action::Write(path.clone())));
    let compact = serde_json::from_str::<serde_json::Value>(&text)
        .unwrap()
        .to_string();
    f.entries.insert(path.clone(), Entry::File(compact));
    assert_protected(&plan(&f), &path);
}

#[test]
fn linked_instructions_back_up_the_files_the_installer_edits() {
    let mut f = fixture();
    let targets = [
        PathBuf::from("/dot/CLAUDE.md"),
        PathBuf::from("/dot/AGENTS.md"),
    ];
    for (path, target) in [
        f.layout.claude().join("CLAUDE.md"),
        f.layout.codex.join("AGENTS.md"),
    ]
    .into_iter()
    .zip(&targets)
    {
        f.entries.insert(
            path,
            Entry::Link {
                target: target.clone(),
                resolved: Some(target.clone()),
                content: Some("personal text".into()),
            },
        );
    }
    let actions = plan(&f);
    for target in &targets {
        assert_protected(&actions, target);
    }
}

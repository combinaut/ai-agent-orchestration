use super::*;

fn merges(value: &serde_json::Value) -> Vec<Action> {
    let mut f = fixture();
    f.entries.insert(
        f.layout.claude().join("settings.json"),
        Entry::File(value.to_string()),
    );
    let mut actions = vec![];
    hooks::merge(&f, &mut actions);
    actions
}

#[test]
fn personal_status_and_allow_entries_survive() {
    let actions = merges(
        &json!({"statusLine":{"command":"mine"},"permissions":{"allow":["mine","Bash(heavy-slot stop *)"]}}),
    );
    assert!(matches!(
        actions.as_slice(),
        [
            Action::Backup(_),
            Action::Merge(_, Change::Session),
            Action::Merge(_, Change::Guard(_)),
            Action::Merge(_, Change::Allow(_)),
            Action::Merge(_, Change::Allow(_))
        ]
    ));
}

#[test]
fn unsupported_hook_shapes_are_untouched() {
    for v in [
        json!({"hooks":[]}),
        json!({"hooks":{"SessionStart":[2]}}),
        json!({"hooks":{"PreToolUse":[{"matcher":4}]}}),
    ] {
        assert_eq!(merges(&v), Vec::<Action>::new());
    }
    assert!(
        !merges(&json!({"permissions":{"allow":1}}))
            .iter()
            .any(|a| matches!(a, Action::Merge(_, Change::Allow(_))))
    );
}

fn refreshes_guard(matcher: &str) -> bool {
    let hook = json!({"command":"python3 ~/.claude/hooks/guard-bash.py"});
    let group = json!({"matcher":matcher,"hooks":[hook]});
    let actions = merges(&json!({"hooks":{"PreToolUse":[group]}}));
    actions
        .iter()
        .any(|a| matches!(a, Action::Merge(_, Change::RefreshGuard(_))))
}

#[test]
fn legacy_guard_refreshes_only_for_bash() {
    for matcher in ["Bash", "^Bash$", "Read,Bash", "Read", "*"] {
        assert_eq!(refreshes_guard(matcher), matcher != "Read", "{matcher}");
    }
}

#[test]
fn invalid_json_is_untouched() {
    let mut f = fixture();
    let path = f.layout.claude().join("settings.json");
    f.entries
        .insert(path.clone(), Entry::File("{broken".into()));
    let actions = plan(&f);
    assert!(!actions.contains(&Action::Backup(path)));
    assert!(!actions.iter().any(|a| matches!(a, Action::Merge(..))));
}

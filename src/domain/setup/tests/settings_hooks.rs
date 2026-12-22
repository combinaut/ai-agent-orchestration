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

fn installed(value: serde_json::Value, patch_version: u64) -> serde_json::Value {
    let mut f = fixture();
    f.integration.claude_version = Some(semver::Version::new(2, 1, patch_version));
    let path = f.layout.claude().join("settings.json");
    f.entries
        .insert(path.clone(), Entry::File(value.to_string()));
    let mut actions = vec![];
    hooks::merge(&f, &mut actions);
    let files = documents(&f, &actions).unwrap();
    files
        .get(&path)
        .map_or(value, |text| serde_json::from_str(text).unwrap())
}

#[test]
fn bash_guard_blocks_hook_failures() {
    let hook = "/hooks/PreToolUse/0/hooks/0";
    let old = installed(json!({}), 294);
    assert!(old.pointer(hook).unwrap().get("onFailure").is_none());
    for doc in [installed(json!({}), 295), installed(old, 296)] {
        let entry = doc.pointer(hook).unwrap();
        assert_eq!(entry["onFailure"], "block");
        assert_eq!(entry["timeout"], 60);
        assert_eq!(installed(doc.clone(), 295), doc);
    }
}

#[test]
fn guard_defaults_preserve_user_choices() {
    let mut old = installed(json!({}), 294);
    let group = &mut old["hooks"]["PreToolUse"][0];
    group["hooks"][0]["onFailure"] = json!("continue");
    let mut broad = group.clone();
    broad["matcher"] = json!("*");
    old["hooks"]["PreToolUse"]
        .as_array_mut()
        .unwrap()
        .push(broad.clone());
    let updated = installed(old, 295);
    let groups = &updated["hooks"]["PreToolUse"];
    assert_eq!(groups[0]["hooks"][0]["onFailure"], "continue");
    assert_eq!(groups[0]["hooks"][0]["timeout"], 60);
    assert_eq!(groups[1], broad);
}

#[test]
fn quotes_paths_as_one_literal_shell_word() {
    for name in ["line\nbreak", "one ' and \" two", "a $HOME; & `cmd`"] {
        let command = format!("ORCH_CONFIG={}", hooks::quote(Path::new(name)));
        assert_eq!(
            shlex::split(&command).unwrap(),
            [format!("ORCH_CONFIG={name}")]
        );
    }
}

use super::*;
use serde_json::Value;

fn merged(f: &mut Facts, original: Option<&Value>) -> Value {
    let path = f.layout.claude().join("settings.json");
    if let Some(value) = original {
        f.entries
            .insert(path.clone(), Entry::File(value.to_string()));
    }
    let actions = plan(f);
    let backups = actions
        .iter()
        .filter(|a| **a == Action::Backup(path.clone()))
        .count();
    assert_eq!(backups, usize::from(original.is_some()));
    let text = documents(f, &actions).unwrap().remove(&path).unwrap();
    f.entries.insert(path.clone(), Entry::File(text.clone()));
    let repeat = plan(f);
    assert!(!repeat.contains(&Action::Backup(path)));
    assert!(!repeat.iter().any(|a| matches!(a, Action::Merge(..))));
    serde_json::from_str(&text).unwrap()
}

fn rules(dir: &str) -> Value {
    let bind =
        |p: &str| format!("Bash(orch bind-self --output {p}/coordinator/watchers/bindings/*)");
    json!([bind("~/.claude"), bind(dir), "Bash(heavy-slot stop *)"])
}

#[test]
fn missing_empty_or_user_supplied_rules() {
    let expected = rules("/home/me/.claude");
    let full = json!({"permissions":{"allow":expected}});
    let partial = json!({"permissions":{"allow":[expected[0]]}});
    for input in [None, Some(&json!({})), Some(&full), Some(&partial)] {
        let result = merged(&mut fixture(), input);
        assert_eq!(result["permissions"]["allow"], expected);
    }
    let mut f = fixture();
    f.layout.home = "/other home".into();
    let result = merged(&mut f, None);
    assert_eq!(result["permissions"]["allow"], rules("/other home/.claude"));
}

#[test]
fn status_refresh_preserves_installed_choices() {
    let mut f = fixture();
    let mut doc = merged(&mut f, None);
    assert_eq!(doc["statusLine"]["refreshInterval"], 5);
    doc["statusLine"] = json!({"type":"command","command":"orch statusline","padding":2});
    let path = f.layout.claude_settings();
    f.entries.insert(path.clone(), Entry::File(doc.to_string()));
    let actions = plan(&f);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Action::Merge(_, Change::RefreshStatus)))
    );
    doc["statusLine"]["refreshInterval"] = json!(5);
    let files = documents(&f, &actions).unwrap();
    let updated: Value = serde_json::from_str(&files[&path]).unwrap();
    assert_eq!(updated["statusLine"], doc["statusLine"]);
    f.entries
        .insert(path.clone(), Entry::File(updated.to_string()));
    assert!(!plan(&f).iter().any(|a| matches!(a, Action::Merge(..))));
    doc["statusLine"]["refreshInterval"] = json!(12);
    f.entries.insert(path, Entry::File(doc.to_string()));
    assert!(!plan(&f).iter().any(|a| matches!(a, Action::Merge(..))));
}

#[test]
fn personal_settings_and_one_backup() {
    let mut f = fixture();
    let input = json!({"statusLine":{"command":"mine"},"hooks":{"Stop":[{"hooks":[{"command":"stop"}]}]},
        "permissions":{"allow":["Bash(ls *)","Read(~/x)"],"deny":["Bash(rm *)"]}});
    let mut result = merged(&mut f, Some(&input));
    assert_eq!(result["statusLine"], input["statusLine"]);
    assert_eq!(result["hooks"]["Stop"][0], input["hooks"]["Stop"][0]);
    assert_eq!(
        result["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "orch update hook || true"
    );
    let allow = result["permissions"]["allow"].as_array().unwrap();
    assert_eq!(allow.len(), 5);
    assert_eq!(
        &allow[..2],
        input["permissions"]["allow"].as_array().unwrap()
    );
    assert_eq!(result["permissions"]["deny"], input["permissions"]["deny"]);
    result["permissions"] = json!({"allow":["Bash(ls *)"]});
    let second = merged(&mut f, Some(&result));
    assert_eq!(second["hooks"], result["hooks"]);
    assert_eq!(second["permissions"]["allow"].as_array().unwrap().len(), 4);
}

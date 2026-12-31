use super::run;
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

fn roster(home: &Path, reply: &str) {
    let bin = home.join("herdr");
    fs::write(&bin, format!("#!/bin/sh\necho '{reply}'\n")).unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o700)).unwrap();
}

fn setup(home: &Path) {
    let dir = home.join("status");
    fs::create_dir(&dir).unwrap();
    for source in ["workspace-w1.md", "Architect::Finder.md"] {
        fs::write(dir.join(source), "## Waits on the user\n- Ship?\n").unwrap();
    }
    roster(home, r#"{"result":{"agents":[]}}"#);
    let (output, mut state) = run(home);
    assert_eq!(output.matches("Ship?").count(), 2);
    state["absent_since"] = serde_json::json!({"workspace-w1.md":1,"Architect::Finder.md":1});
    fs::write(home.join("state"), state.to_string()).unwrap();
}

#[test]
fn absent_owners_return_with_the_same_generation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    setup(home);
    let (output, state) = run(home);
    assert_eq!(output, "Nothing waits on you.\n");
    roster(
        home,
        r#"{"result":{"agents":[{"name":"new","workspace_id":"w1","tokens":{"role":"architect"}},{"name":"Architect::Finder","workspace_id":"w2"}]}}"#,
    );
    let (output, restored) = run(home);
    assert_eq!(output.matches("Ship?").count(), 2);
    assert_eq!(state["first_seen"], restored["first_seen"]);
}

#[test]
fn unreadable_roster_keeps_waits_visible() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    setup(home);
    assert_eq!(run(home).0, "Nothing waits on you.\n");
    roster(home, "broken");
    let (output, state) = run(home);
    assert_eq!(output.matches("Ship?").count(), 2);
    assert!(state["inactive_sources"].is_null());
    assert!(
        state["absent_since"]
            .as_object()
            .is_none_or(serde_json::Map::is_empty)
    );
}

#[test]
fn pane_questions_survive_workspace_absence() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    setup(home);
    roster(
        home,
        r#"{"result":{"agents":[{"name":"Worker","workspace_id":"w1","tokens":{"role":"worker"},"orch_questions":["Proceed?"]},{"name":"Coordinator","workspace_id":"w2","orch_questions":["Choose?"]}]}}"#,
    );
    let mut state = run(home).1;
    state["absent_since"]["workspace-w2.md"] = 1.into();
    fs::write(home.join("state"), state.to_string()).unwrap();
    let output = run(home).0;
    assert!(
        output.contains("Proceed?") && output.contains("Choose?"),
        "{output}"
    );
    assert!(!output.contains("Ship?"));
}

use super::*;

#[test]
fn close_reuses_case_insensitive_heading() {
    let text = append("## closed workers\n- Existing recovery\n", "- New recovery");
    assert_eq!(
        text,
        "## closed workers\n- Existing recovery\n- New recovery\n"
    );
}
use serde_json::json;

#[test]
fn ownership() {
    let lead = json!({"name":"lead","workspace_id":"team","tokens":{"role":"architect"}});
    let name = caller("a", &lead, "team").unwrap();
    assert!(caller("a", &lead, "other").is_err());
    assert_eq!(
        check_target("a", "a", "team").unwrap_err().to_string(),
        "an architect never closes its own pane"
    );
    let agent = json!({"workspace_id":"work","name":"job","terminal_title_stripped":"Architect::lead status"});
    assert_eq!(worker_workspace("p", &agent).unwrap(), "work");
    let row = json!({"tokens":{"owner":"team"}});
    assert!(facts(name.clone(), "p", "team", &agent, &row).is_ok());
    assert!(facts(name, "p", "other", &agent, &row).is_err());
}

#[test]
fn invalid_caller() {
    let mut lead = json!({"name":"../escape","tokens":{"role":"architect"},"workspace_id":"team"});
    assert!(
        caller("a", &lead, "team")
            .unwrap_err()
            .to_string()
            .contains("not a file name")
    );
    lead["name"] = "lead".into();
    lead["tokens"]["role"] = "worker".into();
    assert!(caller("a", &lead, "team").is_err());
    assert!(check_target("p", "a", "").is_err());
    assert!(
        facts(
            "lead".into(),
            "p",
            "team",
            &json!({}),
            &json!({"tokens":{}})
        )
        .is_err()
    );
}
#[test]
fn custom_worker_titles_allow_close() {
    for title in ["Auth", "A quick fix"] {
        let mut row = json!({"workspace_id":"work","name":"job","terminal_title_stripped":title});
        assert!(worker_workspace("p", &row).is_ok());
        row["tokens"] = json!({"role":"architect"});
        assert!(worker_workspace("p", &row).is_err());
        row["tokens"] = json!({});
        row["terminal_title_stripped"] = json!("Architect::Tooling");
        assert!(worker_workspace("p", &row).is_err());
    }
}

#[test]
fn protected_workers() {
    for mut target in [
        json!({"name":"Architect::x"}),
        json!({"tokens":{"role":"coordinator"}}),
        json!({"tokens":{"role":"architect"}}),
    ] {
        target["workspace_id"] = "work".into();
        assert!(worker_workspace("p", &target).is_err());
    }
}

#[test]
fn history() {
    let mut text = String::from("# Head\n## Closed workers\ncomment\n\n## Next\n- keep\n");
    for i in 0..12 {
        text = append(&text, &format!("- {i}"));
    }
    assert!(text.starts_with("# Head\n## Closed workers\ncomment\n- 2\n"));
    assert!(text.ends_with("- 11\n\n## Next\n- keep\n"));
    assert_eq!(append("x\n", "- a"), "x\n\n## Closed workers\n- a\n");
}

#[test]
fn mismatched_panes_are_refused() {
    let agent =
        json!({"pane_id":"other","workspace_id":"w","name":"lead","tokens":{"role":"architect"}});
    assert!(caller("p", &agent, "w").is_err());
    assert!(worker_workspace("p", &agent).is_err());
}
#[test]
fn name_only_coordinator_is_protected() {
    assert!(worker_workspace("p", &json!({"name":"coordinator","workspace_id":"w"})).is_err());
}

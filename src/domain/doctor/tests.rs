use super::*;

#[test]
fn heartbeat_grace_is_inclusive() {
    for (name, limit) in [("audit", 4500.), ("pulls", 900.), ("host", 900.)] {
        let fresh = |age| watchers(true, |n| Some(if n == name { age } else { 0. })).ok;
        assert!(fresh(limit));
        assert!(!fresh(limit + 0.1));
    }
    assert!(watchers(false, |n| (!matches!(n, "audit" | "pulls")).then_some(900.)).ok);
}

#[test]
fn placeholders_require_both_delimiters() {
    for s in ["", "<>", "<model>"] {
        assert!(!filled(s));
    }
    for s in ["<model", "model>", "model"] {
        assert!(filled(s));
    }
}

#[test]
fn exports_prevent_model_edits() {
    let values: Values = model_keys("claude")
        .map(|s| (s.env, "opus-1".into()))
        .collect();
    let mut catalog = models::Catalog {
        ids: vec!["opus-2".into()],
        ..Default::default()
    };
    let changes = |exports: &Values, catalog: &mut models::Catalog| {
        catalog.advise("claude", &values, exports).unwrap().changes
    };
    assert!(!changes(&Values::new(), &mut catalog).is_empty());
    assert!(changes(&values, &mut catalog).is_empty());
    for id in ["opus-2", "other-1"] {
        catalog.ids = vec![id.into()];
        let advice = catalog.advise("claude", &values, &values).unwrap();
        assert_eq!(advice.needs_you.len(), model_keys("claude").count());
        assert!(
            model_keys("claude")
                .zip(&advice.needs_you)
                .all(|(setting, step)| {
                    step.matches(setting.env).count() == 1
                        && advice.message.matches(setting.env).count() == 1
                        && !step.contains("Models page")
                })
        );
    }
}

#[test]
fn listed_setup_defaults_need_no_model_changes() {
    for (family, ids) in [
        ("codex", ["gpt-6.1-sol", "gpt-6.2-sol", "gpt-6.3-astra"]),
        (
            "gemini",
            [
                "gemini-4-neon-medium",
                "gemini-4-hydrogen-medium",
                "gemini-4-neon-high",
            ],
        ),
    ] {
        let tool = crate::domain::agents::providers::wizard::TOOLS
            .iter()
            .find(|tool| tool.id == family)
            .unwrap();
        let values = model_keys(family)
            .zip(tool.defaults)
            .map(|(setting, model)| (setting.env, model.into()))
            .collect();
        let mut catalog = models::Catalog {
            ids: ids.map(String::from).into(),
            ..Default::default()
        };
        let finding = catalog.advise(family, &values, &Values::new()).unwrap();
        assert!(finding.ok, "{}", finding.message);
        assert!(finding.changes.is_empty());
    }
}

#[test]
fn preview_build_order() {
    let current = "2026-02-03-ab";
    for (release, ok) in [
        (current, true),
        ("2026-02-02-ac", true),
        ("2026-02-03-aa", false),
        ("2026-02-04-ab", false),
    ] {
        assert_eq!(
            version::compare("herdr", current, release, vec![])
                .unwrap()
                .ok,
            ok
        );
    }
}

use super::*;

fn file(text: &str) -> Result<Layer> {
    Layer::parse("settings".into(), text, "/home/test", &mut vec![])
}

const INVALID: &[(&str, &str)] = &[
    ("pr.nope=1", "pr.nope: unknown key"),
    (
        "guard.big_repo=true",
        "guard.big_repo: is a repo setting; set it in a repo's .orchestration.toml or .orchestration.local.toml",
    ),
    (
        "heavy_slots.max=true",
        "heavy_slots.max: must be an integer, got bool",
    ),
    (
        "models.codex_smart_reasoning_effort='X'",
        "models.codex_smart_reasoning_effort: must be one lowercase word, such as low, medium or high",
    ),
    (
        "statusline.blocks=['usage','usage']",
        "statusline.blocks: duplicate entry \"usage\"",
    ),
    (
        "providers.enabled=['pi']",
        "providers.enabled: must include \"claude\" (the Coordinator and the architects run on it)",
    ),
    (
        "providers.claude=[]",
        "providers.claude: must name at least one of haiku, sonnet, opus, fable",
    ),
    (
        "pr.author=\"\\u0000\"",
        "pr.author: contains a NUL character",
    ),
    (
        "legacy.extra_pattern='x'",
        "legacy.extra_pattern: was removed; run orch setup to comment it out and print [[legacy.rules]] for .orchestration.local.toml",
    ),
    (
        "[pr\n",
        "invalid TOML: Expected ']' at the end of a table declaration (at line 1, column 4)",
    ),
    (
        "pr.author = ",
        "invalid TOML: Invalid value (at end of document)",
    ),
];
#[test]
fn file_scope_types_and_lists() {
    for &(text, reason) in INVALID {
        let error = file(text).err().unwrap();
        assert_eq!(error.0, format!("settings: {reason}"), "{text}");
    }
}

#[test]
fn exports_override_files_including_empty_strings() {
    let layer = file("watchers.path=['~/bin']\npr.author='a'\nheavy_slots.max=3").unwrap();
    let env = Values::from([
        ("ORCH_PR_AUTHOR", String::new()),
        ("ORCH_HEAVY_SLOTS_MAX", "09".into()),
    ]);
    let result = resolve("/home/test", &env, &layer);
    assert_eq!(result["ORCH_PATH"], "/home/test/bin");
    assert_eq!(result["ORCH_PR_AUTHOR"], "");
    assert_eq!(result["ORCH_HEAVY_SLOTS_MAX"], "09");
    assert_eq!(result["ORCH_HOG_GB"], "3");
    assert!(!result.contains_key("ORCH_BIG_REPO"));
}

#[test]
fn invalid_architect_names_are_rejected_in_files_and_exports() {
    assert!(file("architects.name_format='fixed'").is_err());
    let env = Values::from([("ORCH_ARCHITECT_NAME_SEPARATOR", "oo".into())]);
    assert!(check_exports(&env).is_err());
}

#[test]
fn exported_efforts_are_checked() {
    for name in [
        "ORCH_CONTROLLER_UNUSED",
        "ORCH_WORKER_EFFORT",
        "ORCH_CODEX_REVIEW_REASONING_EFFORT",
    ] {
        let env = exports(|key| (key == name).then(|| "NOT VALID".into()));
        assert_eq!(
            check_exports(&env).is_ok(),
            name == "ORCH_CONTROLLER_UNUSED"
        );
    }
}

#[test]
fn active_quota_uses_latest_expiration_and_family_order() {
    let json = r#"{"worker_avoidances":{"gemini":91,"claude":42,"codex":10,"pi":800},"worker_preference":{"avoid":"claude","until":60.5}}"#;
    assert_eq!(
        quota::lines(json, 10.0),
        "ORCH_WORKER_AVOID=claude,gemini\nORCH_WORKER_AVOID_UNTIL=1970-01-01T00:01:00.500000+00:00,1970-01-01T00:01:31+00:00\n"
    );
    assert_eq!(quota::lines(json, 91.0), quota::lines("bad", 0.0));
}

#[test]
fn exported_blocks_and_finalize_warnings() {
    let env = Values::from([
        (
            "ORCH_STATUSLINE_BLOCKS",
            "usage,unknown,model,usage,unknown".into(),
        ),
        (
            "ORCH_REVIEW_FINALIZE_COMMANDS",
            "/finalize-code-comments".into(),
        ),
    ]);
    let mut warnings = vec![];
    let lines = print("", &env, &file("").unwrap(), "", 0.0, &mut warnings).unwrap();
    assert!(lines.contains("ORCH_STATUSLINE_BLOCKS=usage,model\n"));
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].ends_with("ignoring unknown entries \"unknown\""));
    assert!(warnings[1].starts_with("ORCH_REVIEW_FINALIZE_COMMANDS sets review.finalize_commands"));
}

#[test]
fn values_stay_on_one_line() {
    let env = Values::from([("ORCH_PR_AUTHOR", "a\nb".into())]);
    let error = print("", &env, &file("").unwrap(), "", 0.0, &mut vec![]).unwrap_err();
    assert_eq!(
        error.0,
        "ORCH_PR_AUTHOR: the value contains a control character; one setting must stay on one line"
    );
}

#[test]
fn numbers_keep_decimal_precision() {
    for (input, expected) in [
        ("999999999999999999999999999", "999999999999999999999999999"),
        ("0xFF", "255"),
        ("-0", "0"),
        ("1_024", "1024"),
        ("1.25e-7", "1.25e-07"),
    ] {
        let parsed = file(&format!("hog.gb={input}")).unwrap();
        assert_eq!(parsed.values["ORCH_HOG_GB"], expected);
    }
}

#[test]
fn empty_worker_effort_is_valid() {
    check_exports(&Values::from([("ORCH_WORKER_EFFORT", String::new())])).unwrap();
}

#[test]
fn tabs_survive_printing() {
    let env = Values::from([("ORCH_PR_AUTHOR", "a\tb".into())]);
    let lines = print("", &env, &file("").unwrap(), "", 0.0, &mut vec![]).unwrap();
    assert!(lines.contains("ORCH_PR_AUTHOR=a\tb\n"));
}

#[test]
fn missing_model_settings() {
    let mut values = resolve("", &Values::new(), &file("").unwrap());
    for model in crate::providers::TOOLS
        .iter()
        .filter_map(|t| t.models.as_ref())
    {
        let [a, b] = model.pair.each_ref().map(|s| s.env);
        assert!(values.remove(a).is_some());
        assert!(values.remove(b).is_some());
    }
    values.insert("ORCH_CURSOR_SMART_MODEL", "active".into());
    models::normalize(&mut values, &mut vec![]).unwrap();
    models::inherit(&mut values);
    assert_eq!(values["ORCH_CURSOR_WORKER_MODEL"], "active");
    assert!(values["ORCH_PROVIDERS"].contains("cursor"));
}

#[test]
fn committed_legacy_keys_require_manual_edits() {
    for (key, replacement) in [
        ("extra_pattern", "[[legacy.rules]]"),
        ("exempt_paths", "legacy.exempt"),
    ] {
        let text = format!("legacy.{key}='old'");
        let error = repo(".orchestration.toml", &text, false)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(replacement) && !error.contains("orch setup"),
            "{error}"
        );
    }
}

mod stay;

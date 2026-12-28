use super::tools::{Detection, Form};
use crate::domain::settings::edit::Draft;

fn form(text: &str) -> Form {
    let mut detected = Detection {
        author: "octo".into(),
        bin: "/opt/herdr".into(),
        socket: "/tmp/socket".into(),
        codex_model: "fixture".into(),
        ..Detection::default()
    };
    detected.found[1] = true;
    Form::new(text, detected, true).unwrap()
}

fn save(form: &Form) -> (toml::Table, Draft) {
    let text = form.render().unwrap();
    let mut draft = Draft::default();
    draft.load(&text).unwrap();
    (text.parse().unwrap(), draft)
}

#[test]
fn answers_preserve_untouched_values() {
    let mut f =
        form("# mine\npr.author=''\n[herdr]\nbin='<later>' # keep\n[models]\narchitect='mine'");
    assert!(!f.fields.iter().any(|v| v.key == "models.architect"));
    let literal = r#"$(touch nope) ' ` $HOME \""#;
    f.fields
        .iter_mut()
        .find(|v| v.key == "herdr.socket")
        .unwrap()
        .text = literal.into();
    f.models[1][1] = "smart".into();
    let text = f.render().unwrap();
    assert!(text.contains("# mine") && text.contains("# keep"));
    assert_eq!(
        text.matches("bin =").count() + text.matches("bin=").count(),
        1
    );
    let (table, _) = save(&f);
    assert_eq!(table["models"]["architect"].as_str(), Some("mine"));
    assert_eq!(table["models"]["codex_worker"].as_str(), Some("fixture"));
    assert_eq!(table["models"]["codex_smart"].as_str(), Some("smart"));
    assert_eq!(table["pr"]["author"].as_str(), Some("octo"));
    assert_eq!(table["herdr"]["bin"].as_str(), Some("/opt/herdr"));
    assert_eq!(table["herdr"]["socket"].as_str(), Some(literal));
}

#[test]
fn cleared_codex_infers_configured_tools() {
    for (input, expected) in [
        ("", "claude"),
        ("models.pi_worker='p'", "claude,pi"),
        ("models.cursor_worker='c'", "claude,cursor"),
        (
            "models.cursor_worker='<cursor-worker-model>'\nmodels.cursor_smart='<cursor-smart-model>'",
            "claude",
        ),
        (
            "models.cursor_worker='<cursor-worker-model>'\nmodels.cursor_smart='c'",
            "claude,cursor",
        ),
        ("models.gemini_worker='g'", "claude,gemini"),
        (
            "models.gemini_worker='<gemini-worker-model>'\nmodels.gemini_smart='<gemini-smart-model>'",
            "claude",
        ),
        (
            "models.gemini_worker='<gemini-worker-model>'\nmodels.gemini_smart='g'",
            "claude,gemini",
        ),
        ("models.pi_models=['lm/pi-listed']", "claude,pi"),
        ("providers.enabled=['claude','codex']", "claude,codex"),
    ] {
        let mut f = form(input);
        f.models[1] = ["-".into(), "-".into()];
        let (table, draft) = save(&f);
        assert_eq!(draft.enabled(), expected, "{input}");
        assert_eq!(table["models"]["codex_worker"].as_str(), Some(""));
        assert_eq!(table["models"]["codex_smart"].as_str(), Some(""));
    }
}

#[test]
fn one_model_serves_both_tiers() {
    let mut f = form("providers.enabled=[]");
    f.models[1] = ["only".into(), "-".into()];
    let (table, draft) = save(&f);
    assert_eq!(table["providers"]["enabled"].as_array().unwrap().len(), 0);
    assert_eq!(table["models"]["codex_smart"].as_str(), Some(""));
    assert!(
        !draft
            .missing_model_keys()
            .iter()
            .any(|s| s.contains("CODEX"))
    );
    let reopened = form(&f.render().unwrap());
    assert_eq!(reopened.models[1], ["only", ""]);
}
#[test]
fn disabled_codex_and_invalid_provider_list() {
    let f = form("providers.enabled=['claude']\npr.author='me'\nherdr.bin='/opt/herdr'");
    assert!(!f.enabled[1]);
    assert_eq!(f.fields[0].text, "me");
    assert_eq!(f.fields[1].text, "/opt/herdr");
    let (_, draft) = save(&f);
    assert!(
        !draft
            .missing_model_keys()
            .iter()
            .any(|s| s.contains("CODEX"))
    );
    let result = Form::new("providers.enabled=['codex']", Detection::default(), true);
    assert!(matches!(result,Err(e) if e.to_string().contains("must include")));
}

#[test]
fn first_run_prefills_and_saves_detected_provider_defaults() {
    let detected = Detection {
        found: [true, true, true, false, false],
        ..Detection::default()
    };
    let f = Form::new("", detected, true).unwrap();
    let (table, _) = save(&f);
    let models = &table["models"];
    for (key, expected) in [
        ("codex_worker", "gpt-6.2-sol"),
        ("codex_smart", "gpt-6.3-astra"),
        ("gemini_worker", "gemini-4-hydrogen-medium"),
        ("gemini_smart", "gemini-4-neon-high"),
    ] {
        assert_eq!(models[key].as_str(), Some(expected));
    }
}

#[test]
fn rerun_prefills_default_for_empty_model() {
    let f = Form::new(
        "providers.enabled=['claude']\n[models]\ncoordinator=''\narchitect=''",
        Detection::default(),
        false,
    )
    .unwrap();
    assert_eq!(
        f.models[0],
        [
            super::tools::TOOLS[0].defaults[0],
            super::tools::TOOLS[0].defaults[1]
        ]
    );
}

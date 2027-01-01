use super::*;
use crate::domain::settings::STAYS;

#[test]
fn an_unknown_time_to_stay_signed_in_is_refused() {
    let check = |value: &str| file(&format!("remote.stay_signed_in = {value}")).err();
    for known in STAYS {
        assert!(check(&format!("\"{known}\"")).is_none(), "{known}");
    }
    for unknown in ["\"\"", "\"for ever\"", "\"31 days\"", "0"] {
        assert!(check(unknown).is_some(), "{unknown}");
    }
    let message = check("\"never\"").unwrap().to_string();
    assert!(message.contains("known: 5 minutes, 1 hour, 12 hours, 7 days, 30 days"));
    let env = exports(|key| (key == "ORCH_REMOTE_STAY_SIGNED_IN").then(|| "never".into()));
    assert!(check_exports(&env).is_err());
}

#[cfg(not(feature = "remote"))]
#[test]
fn saving_without_remote_preserves_the_popup_setting() {
    let home = tempfile::tempdir().unwrap();
    let store = crate::test_store(&home.path().join("settings.toml"), true);
    let text = "herdr.remote_popup = false\nremote.stay_signed_in = '7 days'\nremote_control.architects = false\n";
    std::fs::write(store.path(), text).unwrap();
    let layer = file(text).unwrap();
    assert!(!layer.values.contains_key("ORCH_HERDR_REMOTE_POPUP"));
    assert_eq!(layer.values["ORCH_REMOTE_STAY_SIGNED_IN"], "7 days");
    assert_eq!(layer.values["ORCH_REMOTE_CONTROL_ARCHITECTS"], "0");
    assert!(file("herdr.remote_popu = false").is_err());
    let mut draft = edit::Draft::default();
    store.reload(&mut draft).unwrap();
    let separator = schema::settings()
        .find(|s| s.key == "architects.name_separator")
        .unwrap();
    draft.stage(separator, "--").unwrap();
    store.save(&mut draft).unwrap();
    let saved = std::fs::read_to_string(store.path()).unwrap();
    assert!(saved.contains("herdr.remote_popup = false"));
    assert_eq!(file(&saved).unwrap().values[separator.env], "--");
}

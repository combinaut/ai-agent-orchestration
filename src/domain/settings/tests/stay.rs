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

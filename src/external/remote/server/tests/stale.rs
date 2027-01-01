//! Pages that are older than their session.
use super::*;

pub(super) fn age(own: &Own, seconds: u64) {
    let by = Duration::from_secs(seconds);
    own.app.sessions.sessions().unwrap().age(by);
}

pub(super) fn check_running(info: &Value, most: u64) {
    let left = info["seconds_left"].as_u64().unwrap();
    assert_eq!(info["signed_in"], true, "{info}");
    assert!((1..=most).contains(&left), "{info}");
}

#[test]
fn an_old_page_is_told_apart_from_a_wrong_code_and_spends_no_code() {
    run(|addr, own| {
        let code = json!({"pair": own.code});
        let mut old = Browser::open(addr);
        assert_eq!(status(&old.post(&json!({"pair": "wrong"}))), "403");
        age(own, 301);
        let mut restarted = Browser::open(addr);
        restarted.cookie = "__Host-orch=AAAAAAAAAAAAAAAAAAAAAA".into();
        for browser in [&mut old, &mut restarted] {
            assert_eq!(status(&browser.post(&code)), "410");
            assert_eq!(status(&browser.post(&json!("login"))), "410");
        }
        old.reload();
        assert_eq!(status(&old.post(&code)), "200");
    });
}

#[test]
fn a_page_outlives_the_passkey_prompt_that_it_started() {
    run(|addr, own| {
        let mut browser = Browser::open(addr);
        age(own, 290);
        let options = json_body(&browser.post(&json!({"pair": own.code})));
        age(own, 290);
        let key: Value = phone(1).register(&options);
        assert_eq!(status(&browser.post(&json!({"register": key}))), "200");
    });
}

#[test]
fn a_sign_in_start_leaves_a_signed_in_session_as_old_as_it_is() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        age(own, 100);
        assert_eq!(status(&browser.post(&json!("login"))), "200");
        let info = json_body(&browser.get("api/session"));
        check_running(&info, 200);
    });
}

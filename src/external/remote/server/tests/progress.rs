use super::*;

#[test]
fn an_existing_phone_cannot_complete_another_phones_progress() {
    run(|addr, own| {
        Browser::signed_in(addr, own);
        let name = "Phone 2".parse().unwrap();
        let code = own.app.auth.issue(name, clock::now()).unwrap();
        own.app.clear_progress();
        let mut browser = Browser::open(addr);
        let options = json_body(&browser.post(&json!({"pair":code.to_string()})));
        let key: Value = phone(2).register(&options);
        assert_eq!(status(&browser.post(&json!({"register":key}))), "200");
        let options = json_body(&browser.post(&json!("login")));
        let answer: Value = phone(1).sign(challenge(&options), 2, VERIFIED);
        assert_eq!(status(&browser.post(&json!({"verify":answer}))), "200");
        assert!(!own.app.progress().signed());
    });
}

#[test]
fn back_revokes_the_code_and_keeps_the_session() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        let code = own
            .app
            .auth
            .issue("Watch".parse().unwrap(), clock::now())
            .unwrap();
        own.app.auth.cancel_pairing().unwrap();
        assert_eq!(
            status(&Browser::open(addr).post(&json!({"pair":code.to_string()}))),
            "403"
        );
        assert_eq!(status(&browser.get("api/safety")), "200");
    });
}

#[test]
fn progress_tracks_login_page_registration_and_sign_in() {
    run(|addr, own| {
        get(addr, "", HOST, "");
        assert!(own.app.progress().wrong);
        let mut browser = Browser::open(addr);
        assert_eq!(status(&browser.get("pair")), "200");
        assert!(own.app.progress().page);
        let options = json_body(&browser.post(&json!({"pair":own.code})));
        let key: Value = phone(1).register(&options);
        browser.post(&json!({"register":key}));
        assert!(own.app.progress().passkey());
        assert!(!own.app.progress().signed());
        let options = json_body(&browser.post(&json!("login")));
        let answer: Value = phone(1).sign(challenge(&options), 1, VERIFIED);
        browser.post(&json!({"verify": answer}));
        assert!(own.app.progress().signed());
    });
}

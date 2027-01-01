use super::*;
use crate::external::remote::log::tests::events;
use std::time::Instant;

#[test]
fn sign_out_ends_the_session_and_needs_the_new_token() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        let null = Value::Null;
        assert_eq!(status(&browser.post_to("signout", &null)), "410");
        assert_eq!(status(&browser.get("api/safety")), "200");
        browser.reload();
        let cookie = browser.cookie.clone();
        assert_eq!(status(&browser.post_to("signout", &null)), "200");
        browser.cookie = cookie;
        assert_eq!(status(&browser.get("api/safety")), "401");
        assert_eq!(status(&browser.post_to("signout", &null)), "200");
        assert_eq!(own.app.sessions.sessions().unwrap().signed_in(), 0);
    });
}

fn kept(own: &Own) -> usize {
    let file = std::fs::read(own.path.with_file_name("sessions.json")).unwrap();
    let file: Value = serde_json::from_slice(&file).unwrap();
    file["sessions"].as_array().unwrap().len()
}

fn wait(done: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(4);
    while !done() && Instant::now() < until {
        std::thread::yield_now();
    }
    assert!(done());
}

#[test]
fn the_answer_to_a_sign_out_comes_after_the_file() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        wait(|| kept(own) == 1);
        assert_eq!(status(&browser.post_to("signout", &Value::Null)), "200");
        assert_eq!(kept(own), 0);
    });
}

#[test]
fn new_sessions_over_the_limit_leave_a_signed_in_phone_alone() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        for n in 0..18 {
            let answer = get(addr, "api/session", HOST, LOGIN);
            assert_eq!(status(&answer), if n < 16 { "200" } else { "429" });
        }
        assert_eq!(status(&browser.get("api/safety")), "200");
    });
}

#[test]
fn lock_out_drops_sessions_without_a_request() {
    run(|addr, own| {
        Browser::signed_in(addr, own);
        let count = || own.app.sessions.sessions().unwrap().signed_in();
        assert_eq!(count(), 1);
        wait(|| kept(own) == 1);
        remove(&own.file, "Phone 1");
        wait(|| count() == 0 && kept(own) == 0);
    });
}

#[test]
fn sign_out_is_logged() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        assert_eq!(status(&browser.post_to("signout", &Value::Null)), "200");
        let events = events(own.path.parent().unwrap());
        assert_eq!(events.last().unwrap().0, "signed out");
    });
}

#[test]
fn sign_out_works_with_a_broken_log() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        std::fs::write(own.path.with_file_name("log.db"), "broken".repeat(99)).unwrap();
        assert_eq!(status(&browser.post_to("signout", &Value::Null)), "200");
        assert_eq!(own.app.sessions.sessions().unwrap().signed_in(), 0);
    });
}

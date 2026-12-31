//! What keeps a session and what ends it.
use super::{
    stale::{age, check_running},
    *,
};

fn use_app(browser: &mut Browser, seconds_ago: u64) -> String {
    browser.post_to("api/activity", &json!(seconds_ago))
}

fn info(browser: &Browser) -> Value {
    json_body(&browser.get("api/session"))
}

#[test]
fn a_session_in_use_outlives_fifteen_minutes() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        for _ in 0..6 {
            age(own, 240);
            assert_eq!(status(&use_app(&mut browser, 0)), "200");
        }
        assert_eq!(status(&browser.get("api/safety")), "200");
        age(own, 300);
        assert_eq!(status(&browser.get("api/safety")), "401");
    });
}

#[test]
fn a_late_report_counts_from_the_use_itself() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        age(own, 200);
        let left = json_body(&use_app(&mut browser, 50)).as_u64().unwrap();
        assert!((240..=250).contains(&left), "{left}");
        for too_old in [300, u64::MAX] {
            assert_eq!(status(&use_app(&mut browser, too_old)), "200");
            check_running(&info(&browser), 250);
        }
        assert_eq!(status(&browser.post_to("api/activity", &json!(-1))), "422");
    });
}

#[test]
fn a_lock_out_ends_a_used_session_at_once() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        age(own, 240);
        assert_eq!(status(&use_app(&mut browser, 0)), "200");
        remove(&own.file, "Phone 1");
        assert_eq!(status(&browser.get("api/safety")), "401");
        assert_eq!(info(&browser)["signed_in"], false);
    });
}

/// The seconds that the browser keeps the cookie of this answer.
fn cookie_time(answer: &str) -> Option<u64> {
    let answer = answer.to_lowercase();
    let cookie = answer.split_once("set-cookie: ")?.1.lines().next()?;
    let time = cookie.split_once("max-age=")?.1;
    time.split(';').next()?.parse().ok()
}

#[test]
fn the_cookie_of_a_signed_out_browser_has_no_end_of_its_own() {
    run(|addr, _| {
        let answer = get(addr, "api/session", HOST, LOGIN);
        assert!(answer.contains("set-cookie: "));
        assert_eq!(cookie_time(&answer), None);
        assert!(!answer.to_lowercase().contains("expires"));
    });
}

#[test]
fn use_renews_the_cookie_once_per_hour() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let renewed = (0..13).filter(|_| {
            age(own, 290);
            let answer = use_app(&mut browser, 0);
            assert_eq!(status(&answer), "200");
            let time = cookie_time(&answer);
            assert!(time.is_none_or(|time| (3890..=3900).contains(&time)));
            time.is_some()
        });
        assert_eq!(renewed.count(), 1);
        assert_eq!(status(&browser.get("api/safety")), "200");
    });
}

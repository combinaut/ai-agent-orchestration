use super::{stale::age, *};

fn read(browser: &Browser, path: &str) -> Value {
    let response = browser.get_from("same-origin", path);
    assert_eq!(status(&response), "200");
    assert!(response.contains("cache-control: no-store"));
    assert!(response.contains("content-type: application/json"));
    json_body(&response)
}

#[test]
fn both_reads_require_the_configured_host_and_login() {
    run(|addr, _| {
        for path in ["api/session", "api/safety"] {
            assert_eq!(status(&get(addr, path, "wrong", LOGIN)), "403");
            assert_eq!(status(&get(addr, path, HOST, "")), "403");
        }
    });
}

#[test]
fn anonymous_session_opens_with_a_usable_token_and_no_safety_access() {
    run(|addr, own| {
        let response = get(addr, "api/session", HOST, LOGIN);
        let info = json_body(&response);
        assert_eq!(info["signed_in"], false);
        assert_eq!(info["seconds_left"], 0);
        assert!(info["device"].is_null());
        let cookie = response
            .split_once("set-cookie: ")
            .unwrap()
            .1
            .split(';')
            .next()
            .unwrap();
        let mut browser = Browser {
            addr,
            cookie: cookie.into(),
            origin: browser::ORIGIN,
            token: info["csrf"].as_str().unwrap().into(),
        };
        assert_eq!(status(&browser.get("api/safety")), "401");
        assert_eq!(status(&browser.post(&json!({"pair": own.code}))), "200");
    });
}

#[test]
fn same_origin_api_reads_leave_idle_time_running() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        let old = browser.token.clone();
        browser.reload();
        age(own, 60);
        let safety = read(&browser, "api/safety");
        assert_eq!(safety["devices"][0]["name"], "Phone 1");
        assert_eq!(safety["devices"][0]["current"], true);
        assert_eq!(safety["log"]["entries"][0]["event"], "signed in");
        let info = read(&browser, "api/session");
        assert_eq!(info["signed_in"], true);
        assert!(info["csrf"] == browser.token && info["csrf"] != old);
        assert!(info["seconds_left"].as_u64().unwrap() <= 240);
        age(own, 241);
        assert_eq!(status(&browser.get("api/safety")), "401");
        assert_eq!(read(&browser, "api/session")["signed_in"], false);
    });
}

#[test]
fn each_session_of_a_device_has_the_same_tag() {
    run(|addr, own| {
        let tag = |browser: &Browser| read(browser, "api/session")["device"].clone();
        let first = tag(&Browser::signed_in(addr, own));
        assert!(first.is_string());
        let mut other = Browser::open(addr);
        other.sign_in(2);
        assert_eq!(tag(&other), first);
    });
}

#[test]
fn removed_device_loses_api_access() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        remove(&own.file, "Phone 1");
        assert_eq!(status(&browser.get("api/safety")), "401");
        assert_eq!(read(&browser, "api/session")["signed_in"], false);
    });
}

#[test]
fn safety_checks_access_before_admission_and_after_the_log_read() {
    run(|addr, own| {
        let phone = Browser::signed_in(addr, own);
        let anonymous = Browser::open(addr);
        let db = rusqlite::Connection::open(own.path.with_file_name("log.db")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        std::thread::scope(|scope| {
            let read_log = || phone.get("api/safety");
            let first = scope.spawn(read_log);
            let second = scope.spawn(read_log);
            wait_for_full_pool(own);
            assert_eq!(status(&anonymous.get("api/safety")), "401");
            assert_eq!(status(&read_log()), "429");
            age(own, 301);
            db.execute_batch("ROLLBACK").unwrap();
            assert_eq!(status(&first.join().unwrap()), "401");
            assert_eq!(status(&second.join().unwrap()), "401");
        });
    });
}

fn wait_for_full_pool(own: &Own) {
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while !own.app.jobs_full() {
        assert!(std::time::Instant::now() < until);
        std::thread::yield_now();
    }
}

#[test]
fn only_a_post_with_the_token_restarts_the_idle_time() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let now = json!(0);
        age(own, 200);
        assert_eq!(status(&browser.get("api/activity")), "405");
        let token = std::mem::replace(&mut browser.token, "wrong".into());
        assert_eq!(status(&browser.post_to("api/activity", &now)), "410");
        assert!(read(&browser, "api/session")["seconds_left"].as_u64() <= Some(100));

        browser.token = token;
        let answer = browser.post_to("api/activity", &now);
        assert_eq!(status(&answer), "200");
        assert!(json_body(&answer).as_u64() >= Some(290));
        age(own, 200);
        assert_eq!(read(&browser, "api/session")["signed_in"], true);

        age(own, 101);
        assert_eq!(status(&browser.post_to("api/activity", &now)), "410");
    });
}

#[test]
fn activity_of_a_removed_device_ends_its_session() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        remove(&own.file, "Phone 1");
        let answer = browser.post_to("api/activity", &json!(0));
        assert_eq!(status(&answer), "401");
        assert_eq!(read(&browser, "api/session")["signed_in"], false);
    });
}

#[test]
fn todo_writes_require_sign_in() {
    run(|addr, _| {
        let mut browser = Browser::open(addr);
        let body = json!({"id":"w-0123456789abcdef","version":"v"});
        assert_eq!(status(&browser.post_to("api/todo/wake", &body)), "401");
        let answer = json!({"id":"w-0123456789abcdef","version":"v","request_id":"0123456789abcdef0123456789abcdef","choice":1});
        assert_eq!(status(&browser.post_to("api/todo/answer", &answer)), "401");
    });
}

#[test]
fn todo_answer_rejects_two_answer_forms() {
    run(|addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        let answer = json!({"id":"w-0123456789abcdef","version":"v","request_id":"0123456789abcdef0123456789abcdef","choice":1,"text":"Other"});
        assert_eq!(status(&browser.post_to("api/todo/answer", &answer)), "410");
        browser.reload();
        assert_eq!(status(&browser.post_to("api/todo/answer", &answer)), "400");
    });
}

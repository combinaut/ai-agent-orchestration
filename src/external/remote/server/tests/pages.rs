use super::{
    stale::{age, check_running},
    *,
};

const PAGES: [&str; 7] = ["", "todo", "agents", "prs", "machine", "safety", "pair"];

fn check_page(page: &str, app: &str) {
    assert_eq!(status(page), "200", "{page}");
    assert!(page.contains("cache-control: no-store"), "{page}");
    assert!(!page.contains("set-cookie"), "{page}");
    assert!(page.ends_with(app), "{page}");
}

#[test]
fn every_address_serves_the_same_page_without_data_or_a_session() {
    run(|addr, own| {
        let anonymous = get(addr, "", HOST, LOGIN);
        let (_, app) = anonymous.split_once("\r\n\r\n").unwrap();
        assert!(app.contains("<div id=\"app\">"), "{app}");
        assert!(app.contains("href=\"\">Reload</a>"), "{app}");
        let browser = Browser::signed_in(addr, own);
        for path in PAGES {
            check_page(&browser.get(path), app);
            check_page(&get(addr, path, HOST, LOGIN), app);
        }
    });
}

#[test]
fn devices_and_log_lead_to_safety() {
    run(|addr, _| {
        for path in ["devices", "log"] {
            let answer = get(addr, path, HOST, LOGIN);
            assert_eq!(status(&answer), "303", "{path}");
            assert!(answer.contains("location: /safety\r\n"), "{answer}");
        }
    });
}

#[test]
fn a_signed_out_browser_gets_no_data() {
    run(|addr, _| {
        let browser = Browser::open(addr);
        for path in ["api/safety", "api/stream"] {
            assert_eq!(status(&browser.get(path)), "401", "{path}");
        }
    });
}

#[test]
fn page_visits_leave_the_idle_time_running() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        age(own, 200);
        for (path, site) in PAGES
            .into_iter()
            .zip(["none", "same-origin"].iter().cycle())
        {
            assert_eq!(status(&browser.get_from(site, path)), "200");
        }
        let info = json_body(&browser.get("api/session"));
        check_running(&info, 100);
    });
}

#[test]
fn a_locked_out_device_is_signed_out_at_once_with_a_new_session() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        remove(&own.file, "Phone 1");
        let answer = browser.get("api/session");
        assert_eq!(json_body(&answer)["signed_in"], false);
        assert!(answer.contains("set-cookie: __Host-orch="));
    });
}

#[test]
fn a_broken_log_is_told_apart_from_an_empty_one() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        std::fs::write(own.path.with_file_name("log.db"), "broken".repeat(99)).unwrap();
        let answer = browser.get("api/safety");
        assert_eq!(status(&answer), "200");
        let safety = json_body(&answer);
        assert!(safety["log"].is_null(), "{safety}");
        assert_eq!(safety["devices"][0]["name"], "Phone 1");
    });
}

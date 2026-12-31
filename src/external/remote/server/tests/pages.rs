use super::*;

/// Seconds until the page goes back to the start.
pub(super) fn refresh(page: &str) -> u64 {
    let (_, rest) = page
        .split_once("http-equiv=\"refresh\" content=\"")
        .unwrap();
    rest.split(';').next().unwrap().parse().unwrap()
}

fn make_idle(own: &Own, seconds: u64) {
    let by = Duration::from_secs(seconds);
    own.app.sessions.sessions().unwrap().age(by);
}

#[test]
fn signed_in_pages_show_agents_devices_and_log() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        let start = browser.get("");
        assert_eq!(status(&start), "303", "{start}");
        assert!(start.contains("location: /agents\r\n"), "{start}");
        for (path, shown) in [
            ("agents", "<h1>Agents</h1>"),
            ("devices", "Phone 1 (this device)"),
            ("log", "signed in"),
        ] {
            let page = browser.get(path);
            assert_eq!(status(&page), "200", "{path}");
            assert!(page.contains(shown), "{path}: {page}");
        }
    });
}

#[test]
fn signed_out_browsers_see_only_sign_in_and_pairing() {
    run(|addr, _| {
        let browser = Browser::open(addr);
        for path in ["agents", "devices", "log"] {
            let page = browser.get(path);
            assert_eq!(status(&page), "303", "{path}");
            assert!(page.contains("location: /\r\n"), "{page}");
        }
        assert_eq!(status(&browser.get("agents/stream")), "401");
        assert!(browser.get("").contains("id=\"login\""));
        assert!(browser.get("pair").contains("id=\"pair\""));
    });
}

#[test]
fn only_the_start_redirect_leaves_the_idle_time_running() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        make_idle(own, 100);
        assert_eq!(status(&browser.get("")), "303");
        let left = own.app.sessions.sessions().unwrap().signed_in();
        assert_eq!(left, 1);
        for path in ["agents", "devices", "log"] {
            make_idle(own, 100);
            assert!(refresh(&browser.get(path)) > 295, "{path}");
        }
    });
}

#[test]
fn only_visits_from_the_own_pages_or_the_owner_count_as_activity() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        for (site, path, counts) in [
            ("same-site", "devices", false),
            ("cross-site", "log", false),
            ("same-origin", "devices", true),
            ("same-site", "log", false),
            ("none", "log", true),
            ("cross-site", "devices", false),
        ] {
            make_idle(own, 50);
            let left = refresh(&browser.get_from(site, path));
            assert_eq!(left > 295, counts, "{path} {site}: {left}");
        }
    });
}

#[test]
fn a_locked_out_device_gets_the_sign_in_page_at_once() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        remove(&own.file, "Phone 1");
        let page = browser.get("");
        assert_eq!(status(&page), "200");
        assert!(page.contains("id=\"login\""), "{page}");
        assert!(!page.contains("Phone 1"));
        assert!(page.contains("set-cookie: __Host-orch="));
    });
}

#[test]
fn a_broken_log_is_named_on_its_page() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        std::fs::write(own.path.with_file_name("log.db"), "broken".repeat(99)).unwrap();
        let page = browser.get("log");
        assert_eq!(status(&page), "200");
        assert!(page.contains("The log cannot be read"), "{page}");
    });
}

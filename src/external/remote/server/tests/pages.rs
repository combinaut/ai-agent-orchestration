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
fn signed_in_pages_show_todo_agents_and_safety_with_legacy_redirects() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        let start = browser.get("");
        assert_eq!(status(&start), "303", "{start}");
        assert!(start.contains("location: /todo\r\n"), "{start}");
        for (path, shown) in [
            ("todo", "<h1>To do</h1>"),
            ("agents", "<h1>Agents</h1>"),
            ("prs", "<h1>PRs</h1>"),
            ("machine", "<h1>Machine</h1>"),
            ("safety", "Phone 1"),
        ] {
            let page = browser.get(path);
            assert_eq!(status(&page), "200", "{path}");
            assert!(page.contains(shown), "{path}: {page}");
        }
        assert!(browser.get("safety").contains("Signed in"));
        for legacy in ["devices", "log"] {
            let resp = browser.get(legacy);
            assert_eq!(status(&resp), "303", "{legacy}");
            assert!(resp.contains("location: /safety\r\n"), "{legacy}: {resp}");
        }
    });
}

#[test]
fn signed_out_browsers_see_only_sign_in_and_pairing() {
    run(|addr, _| {
        let browser = Browser::open(addr);
        for path in [
            "todo", "agents", "prs", "machine", "safety", "devices", "log",
        ] {
            let page = browser.get(path);
            assert_eq!(status(&page), "303", "{path}");
            assert!(page.contains("location: /\r\n"), "{page}");
        }
        assert_eq!(status(&browser.get("agents/stream")), "401");
        assert_eq!(status(&browser.get("stream?screen=todo")), "401");
        assert_eq!(status(&browser.get("stream?screen=prs")), "401");
        assert_eq!(status(&browser.get("stream?screen=machine")), "401");
        assert!(browser.get("").contains("id=\"login\""));
        assert!(browser.get("pair").contains("id=\"pair\""));
    });
}

#[test]
fn only_the_start_redirect_leaves_the_idle_time_running() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        make_idle(own, 15);
        assert_eq!(status(&browser.get("")), "303");
        assert!(refresh(&browser.get_from("same-site", "todo")) <= 286);
        for path in ["todo", "agents", "prs", "machine", "safety"] {
            make_idle(own, 10);
            assert!(refresh(&browser.get(path)) > 295, "{path}");
        }
    });
}

#[test]
fn only_visits_from_the_own_pages_or_the_owner_count_as_activity() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        for (site, path, counts) in [
            ("same-site", "todo", false),
            ("cross-site", "safety", false),
            ("same-origin", "todo", true),
            ("same-site", "safety", false),
            ("none", "safety", true),
            ("cross-site", "agents", false),
        ] {
            make_idle(own, 15);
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
fn a_broken_log_is_named_on_safety_page() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        std::fs::write(own.path.with_file_name("log.db"), "broken".repeat(99)).unwrap();
        let page = browser.get("safety");
        assert_eq!(status(&page), "200");
        assert!(page.contains("The log cannot be read"), "{page}");
    });
}

use super::*;
use std::sync::{Arc, Mutex, mpsc};

fn gated_source() -> (Source, mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let entered_tx = Mutex::new(Some(entered_tx));
    let release_rx = Mutex::new(release_rx);
    let source: Source = Arc::new(move |t| {
        if let Some(tx) = entered_tx.lock().unwrap().take() {
            let _ = tx.send(());
            let _ = release_rx.lock().unwrap().recv();
        }
        Ok(sample_snapshot("Coordinator", t))
    });
    (source, entered_rx, release_tx)
}

#[test]
fn first_refresh_after_device_removal_sends_locked_not_agents() {
    let (source, entered, release) = gated_source();
    run_agents(source, Duration::from_secs(30), move |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let mut stream = open_stream(addr, &browser.cookie);
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        remove(&own.file, "Phone 1");
        release.send(()).unwrap();
        let body = read_until(&mut stream, "event: locked");
        assert!(body.contains("event: locked\n"), "{body}");
        assert!(!body.contains("Coordinator"), "{body}");
    });
}

fn end_session(browser: &mut Browser, own: &Own, sign_out: bool) {
    if sign_out {
        let page = browser.get("devices");
        let token = page
            .split_once("name=\"csrf\" content=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap();
        browser.token = token.into();
        assert_eq!(status(&browser.post_to("signout", &json!(null))), "200");
        return;
    }
    own.app
        .sessions
        .sessions()
        .unwrap()
        .age(Duration::from_secs(301));
}

#[test]
fn first_refresh_after_sign_out_and_expiry_sends_no_agents() {
    for sign_out in [true, false] {
        let (source, entered, release) = gated_source();
        run_agents(source, Duration::from_secs(30), move |addr, own| {
            let mut browser = Browser::signed_in(addr, own);
            let mut stream = open_stream(addr, &browser.cookie);
            entered.recv_timeout(Duration::from_secs(2)).unwrap();
            end_session(&mut browser, own, sign_out);
            release.send(()).unwrap();
            let body = read_until(&mut stream, "event: locked");
            assert!(body.contains("event: locked\n"), "{body}");
            assert!(!body.contains("Coordinator"), "{body}");
        });
    }
}

#[test]
fn awaited_agents_page_redirects_after_lockout_during_refresh() {
    let (source, entered, release) = gated_source();
    run_agents(source, Duration::from_secs(30), move |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let cookie = browser.cookie.clone();
        let handle = std::thread::spawn(move || {
            let b = Browser {
                addr,
                origin: browser.origin,
                cookie,
                token: String::new(),
            };
            b.get("agents")
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        remove(&own.file, "Phone 1");
        release.send(()).unwrap();
        let page = handle.join().unwrap();
        assert_eq!(status(&page), "303", "{page}");
        assert!(!page.contains("Coordinator"), "{page}");
    });
}

#[test]
fn sign_out_during_initial_refresh_sends_locked_before_release() {
    let (source, entered, release) = gated_source();
    run_agents(source, Duration::from_secs(30), move |addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        let mut stream = open_stream(addr, &browser.cookie);
        entered.recv_timeout(Duration::from_secs(2)).unwrap();
        end_session(&mut browser, own, true);
        let body = read_until(&mut stream, "event: locked");
        let _ = release.send(());
        assert!(body.contains("event: locked\n"), "{body}");
        assert!(!body.contains("Coordinator"), "{body}");
    });
}

#[test]
fn dropped_quiet_stream_releases_lease_promptly() {
    let source: Source = Arc::new(|t| Ok(sample_snapshot("Coordinator", t)));
    run_agents(source, Duration::from_secs(30), |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let mut s1 = open_stream(addr, &browser.cookie);
        let first = read_until(&mut s1, "Coordinator");
        assert!(first.starts_with("HTTP/1.1 200"), "{first}");
        drop(s1);
        assert!(
            own.app
                .agents
                .wait_active_streams(0, Duration::from_secs(2))
        );
        let mut s2 = open_stream(addr, &browser.cookie);
        let second = read_until(&mut s2, "Coordinator");
        assert!(second.starts_with("HTTP/1.1 200"), "{second}");
    });
}

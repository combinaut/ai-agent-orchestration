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
        let page = browser.get("safety");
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

fn open_screen_stream(addr: SocketAddr, cookie: &str, screen: &str) -> Client {
    let mut stream = connect(addr);
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let req = format!(
        "GET /stream?screen={screen} HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}Cookie: {cookie}\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).unwrap();
    stream
}

#[test]
fn unified_stream_enforces_screen_validation_and_cross_screen_device_cap() {
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(3));
    let source = badge_source(count.clone());
    run_multi(source, Duration::from_secs(30), move |addr, own| {
        let browser = Browser::signed_in(addr, own);
        assert_eq!(status(&browser.get("stream?screen=bogus")), "400");
        assert_eq!(status(&browser.get("stream")), "400");

        let mut todo_stream = open_screen_stream(addr, &browser.cookie, "todo");
        let first = read_until(&mut todo_stream, "event: badge\ndata: 3\n");
        assert!(first.contains("event: badge\ndata: 3\n"));
        count.store(0, std::sync::atomic::Ordering::Relaxed);
        let next = read_until(&mut todo_stream, "event: badge\ndata: 0\n");
        assert!(next.contains("event: badge\ndata: 0\n"));
        assert!(first.contains("event: todo\n") && first.contains("event: badge\n"));
        assert_eq!(status(&browser.get("stream?screen=agents")), "429");
        assert_eq!(status(&browser.get("stream?screen=prs")), "429");
        assert_eq!(status(&browser.get("stream?screen=machine")), "429");
        assert_eq!(status(&browser.get("stream?screen=safety")), "429");

        drop(todo_stream);
        check_screens(addr, own, &browser.cookie);
    });
}

fn badge_source(current: Arc<std::sync::atomic::AtomicUsize>) -> MultiSource {
    Box::new(move |now, _| {
        let mut todo = crate::domain::remote::todo::empty(now);
        todo.omitted = current.load(std::sync::atomic::Ordering::Relaxed);
        Collected {
            agents: Ok(sample_snapshot("Coordinator", now)),
            todo: Ok(todo),
            prs: Some(Ok(crate::domain::remote::prs::empty(now))),
            machine: Some(Ok(crate::domain::remote::machine::empty(now))),
        }
    })
}
fn check_screens(addr: SocketAddr, own: &Own, cookie: &str) {
    for name in ["prs", "machine"] {
        assert!(
            own.app
                .agents
                .wait_active_streams(0, Duration::from_secs(2))
        );
        let mut stream = open_screen_stream(addr, cookie, name);
        assert!(read_until(&mut stream, "event: badge").contains(&format!("event: {name}\n")));
    }
    assert!(
        own.app
            .agents
            .wait_active_streams(0, Duration::from_secs(2))
    );
    let mut safety_stream = open_screen_stream(addr, cookie, "safety");
    let safety_ev = read_until(&mut safety_stream, "event: badge");
    assert!(safety_ev.contains("event: badge\n") && !safety_ev.contains("event: agents\n"));
}

mod admission;
use super::*;
use std::time::Instant;

pub(super) fn additional(addr: SocketAddr, own: &Own, n: u8) -> Browser {
    let name = format!("Phone {n}").parse().unwrap();
    let code = own.app.auth.issue(name, clock::now()).unwrap();
    let mut browser = Browser::open(addr);
    let options = json_body(&browser.post(&json!({"pair":code.to_string()})));
    let key: Value = phone(n).register(&options);
    assert_eq!(status(&browser.post(&json!({"register":key}))), "200");
    let options = json_body(&browser.post(&json!("login")));
    let answer: Value = phone(n).sign(challenge(&options), 1, VERIFIED);
    assert_eq!(status(&browser.post(&json!({"verify":answer}))), "200");
    browser.reload();
    browser
}

fn hold(browser: &Browser) -> Client {
    let mut stream = connect(browser.addr);
    write!(stream,"POST /api/chat/upload HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n{LOGIN}Cookie: {}\r\nx-csrf: {}\r\nx-message-id: {ID}\r\nx-file-id: {FILE}\r\nx-file-name: a.pdf\r\nx-file-size: 3\r\nContent-Length: 3\r\n\r\na",browser.cookie,browser.token).unwrap();
    let start = Instant::now();
    while status(&upload(browser, "check", "")) != "409" {
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::yield_now();
    }
    stream
}

fn finish(mut client: Client) -> String {
    let mut response = String::new();
    client.write_all(b"bc").unwrap();
    client.read_to_string(&mut response).unwrap();
    status(&response).into()
}

#[test]
fn upload_pressure_leaves_chat_available() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut a = Browser::signed_in(addr, own);
            a.reload();
            let b = additional(addr, own, 2);
            let mut c = additional(addr, own, 3);
            let first = hold(&a);
            let second = hold(&b);
            assert_eq!(status(&upload(&a, "upload", "abc")), "409");
            for _ in 0..2 {
                let refusal = upload(&c, "upload", "abc");
                assert_eq!(status(&refusal), "429");
                assert!(refusal.contains("retry-after: 1\r\n"));
                assert_eq!(status(&c.post_to(SENT, &json!({"ids":[ID]}))), "200");
            }
            assert_eq!(finish(first), "200");
            assert_eq!(status(&upload(&c, "upload", "abc")), "200");
            assert_eq!(finish(second), "200");
        },
    );
}

#[test]
fn upload_ends_on_signout() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut a = Browser::signed_in(addr, own);
            a.reload();
            let mut stream = hold(&a);
            assert_eq!(status(&a.post_to("signout", &json!({}))), "200");
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert_eq!(status(&response), "401");
        },
    );
}

#[test]
fn upload_refreshes_idle_only_on_writes() {
    agents::run_agents(
        Arc::new(|_| Err("offline".into())),
        Duration::from_secs(60),
        |addr, own| {
            let mut a = Browser::signed_in(addr, own);
            a.reload();
            let age = || {
                own.app
                    .sessions
                    .sessions()
                    .unwrap()
                    .age(Duration::from_mins(4));
            };
            age();
            let mut stream = hold(&a);
            wait_for_touch(own);
            age();
            stream.write_all(b"b").unwrap();
            wait_for_touch(own);
            age();
            stream.write_all(b"c").unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert_eq!(status(&response), "200");
            age();
            assert_eq!(status(&upload(&a, "check", "")), "200");
            age();
            assert_eq!(status(&upload(&a, "check", "")), "410");
        },
    );
}

fn wait_for_touch(own: &Own) {
    let start = Instant::now();
    loop {
        let rows = own.app.sessions.sessions().unwrap().activity(clock::now());
        if rows.iter().any(|(_, idle)| *idle < 10) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::yield_now();
    }
}

#[test]
fn upload_publish_waits_for_busy_jobs() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let mut client = hold(&phone);
        let db = rusqlite::Connection::open(own.path.with_file_name("log.db")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| phone.get("api/safety"));
            let second = scope.spawn(|| phone.get("api/safety"));
            super::super::api::wait_for_full_pool(own);
            client.write_all(b"bc").unwrap();
            client
                .set_read_timeout(Some(Duration::from_millis(250)))
                .unwrap();
            let early = client.peek(&mut [0; 1]);
            db.execute_batch("ROLLBACK").unwrap();
            assert!(early.is_err(), "upload returned before a job was free");
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            assert_eq!(status(&response), "200");
            first.join().unwrap();
            second.join().unwrap();
        });
    });
}

#[test]
fn upload_stop_clears_the_open_part() {
    run(|addr, own| {
        let mut phone = Browser::signed_in(addr, own);
        phone.reload();
        let _stream = hold(&phone);
        wait_for_touch(own);
        let log = &own.app.auth.log;
        let dir = log.directory().unwrap();
        let has_part = || {
            dir.read_dir()
                .unwrap()
                .any(|e| e.unwrap().path().extension().unwrap() == "part")
        };
        let start = Instant::now();
        while !has_part() {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::yield_now();
        }
        tokio::runtime::Handle::current().block_on(shutdown(&own.app, log.clone()));
        assert!(!has_part());
    });
}

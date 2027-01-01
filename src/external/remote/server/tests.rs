mod agents;
mod api;
mod assets;
mod browser;
mod limits;
mod pages;
mod progress;
mod sessions;
mod stale;
mod usage;

use super::*;
use crate::external::remote::{
    devices::tests::remove,
    phone::{Phone, VERIFIED, challenge},
};
use browser::{Browser, HOST, LOGIN, Own, connect, get, json_body, phone, run, status};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream as Client},
};

#[test]
fn registering_does_not_sign_in() {
    run(|addr, own| {
        let mut browser = Browser::open(addr);
        let options = json_body(&browser.post(&json!({"pair": own.code})));
        let key: Value = phone(1).register(&options);
        assert_eq!(status(&browser.post(&json!({"register": key}))), "200");
        assert_eq!(status(&browser.get("api/safety")), "401");
    });
}

#[test]
fn lock_out_ends_a_session_at_the_next_request() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        assert_eq!(status(&browser.get("api/safety")), "200");
        remove(&own.file, "Phone 1");
        assert_eq!(status(&browser.get("api/safety")), "401");
    });
}

#[test]
fn damaged_device_file_stops_every_page() {
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        let saved = std::fs::read(&own.path).unwrap();
        std::fs::write(&own.path, "half").unwrap();
        for path in [
            "",
            "app.js",
            "app.webmanifest",
            "h180.png",
            "h192.png",
            "h512.png",
            "licenses.txt",
            "todo",
            "safety",
            "pair",
            "devices",
            "api/session",
            "api/safety",
            "api/stream",
        ] {
            assert_eq!(status(&browser.get(path)), "503", "{path}");
        }
        std::fs::write(&own.path, saved).unwrap();
        assert_eq!(status(&browser.get("api/safety")), "200");
    });
}

#[test]
fn pairing_code_authorizes_one_start() {
    run(|addr, own| {
        for (code, status) in [("fail", 403), (&own.code, 200), (&own.code, 403)] {
            let response = Browser::open(addr).post(&json!({"pair": code}));
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
        }
    });
}

#[test]
fn wrong_origin_fails() {
    run(|addr, own| {
        let mut browser = Browser::open(addr);
        browser.origin = "https://other.example.ts.net";
        assert_eq!(status(&browser.post(&json!({"pair": own.code}))), "403");
    });
}

#[test]
fn wrong_csrf_is_refused() {
    run(|addr, own| {
        let mut browser = Browser::open(addr);
        browser.token = "bad".into();
        assert_eq!(status(&browser.post(&json!({"pair": own.code}))), "410");
    });
}

#[test]
fn the_right_login_alone_shows_no_devices() {
    run(|addr, _| assert_eq!(status(&get(addr, "api/safety", HOST, LOGIN)), "401"));
}

#[test]
fn duplicate_login_is_forbidden() {
    run(|addr, _| {
        let response = get(addr, "", HOST, &format!("{LOGIN}{LOGIN}"));
        assert!(response.starts_with("HTTP/1.1 403"));
    });
}

#[test]
fn host_and_login_are_exact() {
    run(|addr, _| {
        for (host, login) in [
            ("other.example.ts.net", LOGIN),
            (HOST, ""),
            (HOST, "Tailscale-User-Login: other\r\n"),
        ] {
            assert!(get(addr, "", host, login).starts_with("HTTP/1.1 403"));
        }
    });
}

#[test]
fn page_disallows_external_scripts_and_framing() {
    run(|addr, _| {
        let page = get(addr, "", HOST, LOGIN);
        assert!(page.contains("content-security-policy: default-src 'none'; script-src 'self';"));
        assert!(page.contains("frame-ancestors 'none'"));
    });
}

#[test]
fn overload_refuses_excess_then_recovers() {
    run(|addr, _| {
        let held: Vec<_> = (0..16).map(|_| connect(addr)).collect();
        for _ in 0..16 {
            let mut extra = connect(addr);
            extra
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            assert_eq!(extra.read(&mut [0]).unwrap(), 0);
        }
        for mut stream in held {
            write!(stream, "GET / HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}\r\n").unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            assert!(response.starts_with("HTTP/1.1 200"));
        }
        assert!(get(addr, "app.js", HOST, LOGIN).starts_with("HTTP/1.1 200"));
        assert_eq!(status(&get(addr, "app.webmanifest", HOST, LOGIN)), "200");
    });
}

#[test]
fn idle_headers_time_out() {
    run(|addr, _| {
        let mut stream = connect(addr);
        stream.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    });
}

#[test]
fn stalled_body_times_out() {
    run(|addr, _| {
        let mut stream = connect(addr);
        stream
            .set_read_timeout(Some(Duration::from_secs(13)))
            .unwrap();
        write!(stream,"POST /auth HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}Origin: https://{HOST}\r\nContent-Type: application/json\r\nContent-Length: 10\r\n\r\n{{").unwrap();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    });
}

#[test]
fn oversized_auth_body_is_rejected() {
    run(|addr, _| {
        let response = Browser::open(addr).post(&json!({"pair": "a".repeat(32768)}));
        assert_eq!(status(&response), "413");
    });
}

#[test]
fn listener_binds_loopback() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let listener = runtime.block_on(bind(0)).unwrap();
    assert!(listener.local_addr().unwrap().ip().is_loopback());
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

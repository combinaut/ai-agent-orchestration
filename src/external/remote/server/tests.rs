mod browser;

use super::*;
use crate::external::remote::phone::Phone;
use browser::{Browser, HOST, LOGIN, ORIGIN, connect, get, json_body, run, status};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream as Client},
};

#[test]
fn registering_does_not_sign_in() {
    run(|addr| {
        let mut browser = Browser::open(addr);
        let phone = Phone {
            seed: 1,
            rp: HOST,
            origin: ORIGIN,
        };
        let options = json_body(&browser.post(&json!({"pair": "code"})));
        let key: Value = phone.register(&options);
        assert_eq!(status(&browser.post(&json!({"register": key}))), "200");
        assert_eq!(status(&browser.get("hello")), "403");
    });
}

#[test]
fn pairing_code_authorizes_one_start() {
    run(|addr| {
        for (code, status) in [("fail", 403), ("code", 200), ("code", 403)] {
            let response = Browser::open(addr).post(&json!({"pair": code}));
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
        }
    });
}

#[test]
fn wrong_origin_fails() {
    run(|addr| {
        let mut browser = Browser::open(addr);
        browser.origin = "https://other.example.ts.net";
        assert_eq!(status(&browser.post(&json!({"pair": "code"}))), "403");
    });
}

#[test]
fn wrong_csrf_fails() {
    run(|addr| {
        let mut browser = Browser::open(addr);
        browser.token = "bad".into();
        assert_eq!(status(&browser.post(&json!({"pair": "code"}))), "403");
    });
}

#[test]
fn forged_identity_cannot_read_hello() {
    run(|addr| assert!(get(addr, "hello", HOST, LOGIN).starts_with("HTTP/1.1 403")));
}

#[test]
fn duplicate_login_is_forbidden() {
    run(|addr| {
        let response = get(addr, "", HOST, &format!("{LOGIN}{LOGIN}"));
        assert!(response.starts_with("HTTP/1.1 403"));
    });
}

#[test]
fn host_and_login_are_exact() {
    run(|addr| {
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
    run(|addr| {
        let page = get(addr, "", HOST, LOGIN);
        assert!(page.contains("content-security-policy: default-src 'none'; script-src 'self';"));
        assert!(page.contains("frame-ancestors 'none'"));
    });
}

#[test]
fn overload_refuses_excess_then_recovers() {
    run(|addr| {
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
        assert!(get(addr, "", HOST, LOGIN).starts_with("HTTP/1.1 200"));
    });
}

#[test]
fn idle_headers_time_out() {
    run(|addr| {
        let mut stream = connect(addr);
        stream.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        assert_eq!(stream.read(&mut [0]).unwrap(), 0);
    });
}

#[test]
fn stalled_body_times_out() {
    run(|addr| {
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
    run(|addr| {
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

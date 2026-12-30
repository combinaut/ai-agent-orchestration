use super::*;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream as Client},
};

const HOST: &str = "test.example.ts.net";
const LOGIN: &str = "Tailscale-User-Login: owner@example.org\r\n";

fn run(test: impl FnOnce(SocketAddr) + Send + 'static) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let listener = bind(0).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let site = Site::new(addr.port(), Some((HOST.into(), "owner@example.org".into()))).unwrap();
        let url = Url::parse(&site.origin).unwrap();
        let rp = WebauthnBuilder::new(HOST, &url).unwrap().build().unwrap();
        let router = http::router(site, auth::Auth::new(rp, "code".into()));
        let server = tokio::spawn(accept(listener, router));
        tokio::task::spawn_blocking(move || test(addr))
            .await
            .unwrap();
        server.abort();
    });
}

fn connect(addr: SocketAddr) -> Client {
    let stream = Client::connect_timeout(&addr, Duration::from_secs(2)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

fn exchange(addr: SocketAddr, request: &str) -> String {
    let mut stream = connect(addr);
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn get(addr: SocketAddr, path: &str, host: &str, login: &str) -> String {
    exchange(
        addr,
        &format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n{login}\r\n"),
    )
}

fn pair(addr: SocketAddr, origin: &str, valid_csrf: bool, code: &str) -> String {
    let page = get(addr, "", HOST, LOGIN);
    let cookie = page
        .split_once("set-cookie: ")
        .unwrap()
        .1
        .split(';')
        .next()
        .unwrap();
    let token = page
        .split_once("name=\"csrf\" content=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let csrf = if valid_csrf { token } else { "bad" };
    let body = serde_json::json!({"pair":code}).to_string();
    exchange(
        addr,
        &format!(
            "POST /auth HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}Cookie: {cookie}\r\nOrigin: {origin}\r\nX-CSRF: {csrf}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn pairing_code_authorizes_one_start() {
    run(|addr| {
        for (code, status) in [("fail", 403), ("code", 200), ("code", 403)] {
            let response = pair(addr, "https://test.example.ts.net", true, code);
            assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
        }
    });
}

#[test]
fn wrong_origin_fails() {
    run(|addr| {
        assert!(
            pair(addr, "https://other.example.ts.net", true, "code").starts_with("HTTP/1.1 403")
        );
    });
}

#[test]
fn wrong_csrf_fails() {
    run(|addr| {
        assert!(
            pair(addr, "https://test.example.ts.net", false, "code").starts_with("HTTP/1.1 403")
        );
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
        let response = pair(
            addr,
            "https://test.example.ts.net",
            true,
            &"a".repeat(32768),
        );
        assert!(response.starts_with("HTTP/1.1 413"));
    });
}

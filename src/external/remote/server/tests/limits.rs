use super::*;
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use std::{io::ErrorKind, sync::mpsc, time::Instant};

const CLIENTS: usize = 300;

/// What arrives until the server closes.
fn answer(addr: SocketAddr, headers: &str) -> String {
    let mut stream = connect(addr);
    let request = format!("GET /app.js HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}{headers}\r\n");
    let _ = stream.write_all(request.as_bytes());
    let mut bytes = Vec::new();
    let _ = stream.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

fn is_served(addr: SocketAddr) -> bool {
    answer(addr, "").starts_with("HTTP/1.1 200")
}

fn wait_until(what: impl Fn() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
}

#[test]
fn more_than_32_headers_are_refused() {
    run(|addr, _| {
        for (more, expected) in [(30, "200"), (62, "431")] {
            let headers = "X-More: 1\r\n".repeat(more);
            assert_eq!(status(&answer(addr, &headers)), expected, "{more}");
        }
    });
}

#[test]
fn headers_over_16_kib_are_refused() {
    run(|addr, _| {
        for (kib, served) in [(12, true), (32, false)] {
            let headers = format!("X-More: {}\r\n", "a".repeat(kib * 1024));
            let answer = answer(addr, &headers);
            assert_eq!(answer.starts_with("HTTP/1.1 200"), served, "{kib}");
        }
    });
}

/// Returns `None` when the machine was too slow to ask 64 times within 900 ms.
fn served_of_64_in_one_second() -> Option<usize> {
    let (send, result) = mpsc::channel();
    run(move |addr, _| {
        let start = Instant::now();
        let served = (0..64).filter(|_| is_served(addr)).count();
        let in_time = start.elapsed() < Duration::from_millis(900);
        wait_until(|| is_served(addr));
        send.send(in_time.then_some(served)).unwrap();
    });
    result.recv().unwrap()
}

#[test]
fn connections_over_32_per_second_are_refused() {
    let served = (0..5).find_map(|_| served_of_64_in_one_second());
    assert_eq!(served, Some(32));
}

fn allow_open_files(count: u64) {
    let limit = getrlimit(Resource::Nofile);
    let wanted = Rlimit {
        current: limit.current.map(|now| now.max(count)),
        ..limit
    };
    setrlimit(Resource::Nofile, wanted).unwrap();
}

fn is_held(mut stream: &Client) -> bool {
    let read = stream.read(&mut [0]);
    read.is_err_and(|e| e.kind() == ErrorKind::WouldBlock)
}

#[test]
fn of_300_clients_16_are_handled_and_a_signed_in_phone_works_after_it() {
    allow_open_files(1024);
    run(|addr, own| {
        let browser = Browser::signed_in(addr, own);
        let clients: Vec<_> = (0..CLIENTS).map(|_| connect(addr)).collect();
        for client in &clients {
            client.set_nonblocking(true).unwrap();
        }
        let held = || clients.iter().filter(|client| is_held(client)).count();
        wait_until(|| held() <= 16);
        assert_eq!(held(), 16);
        drop(clients);
        wait_until(|| is_served(addr));
        assert_eq!(status(&browser.get("api/safety")), "200");
    });
}

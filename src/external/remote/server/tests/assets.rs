use super::*;
use sha2::Digest;

const FILES: [(&str, &str); 7] = [
    ("app.js", "text/javascript; charset=utf-8"),
    ("app.css", "text/css; charset=utf-8"),
    ("app.webmanifest", "application/manifest+json"),
    ("h180.png", "image/png"),
    ("h192.png", "image/png"),
    ("h512.png", "image/png"),
    ("licenses.txt", "text/plain; charset=utf-8"),
];

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; manifest-src 'self'; img-src 'self' blob:";

fn asset(addr: SocketAddr, path: &str, extra: &str) -> (String, Vec<u8>) {
    let mut stream = connect(addr);
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {HOST}\r\n{LOGIN}{extra}\r\n"
    )
    .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let end = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let body = response.split_off(end + 4);
    (String::from_utf8(response).unwrap(), body)
}

#[test]
fn the_app_needs_the_right_host_and_login() {
    run(|addr, _| {
        for path in std::iter::once("").chain(FILES.map(|(path, _)| path)) {
            assert_eq!(status(&get(addr, path, "wrong", LOGIN)), "403", "{path}");
            assert_eq!(status(&get(addr, path, HOST, "")), "403", "{path}");
            assert_eq!(status(&asset(addr, path, "").0), "200", "{path}");
        }
    });
}

#[test]
fn page_and_assets_share_the_same_content_policy() {
    run(|addr, _| {
        for path in std::iter::once("").chain(FILES.map(|(path, _)| path)) {
            let (headers, _) = asset(addr, path, "");
            let policy = headers
                .lines()
                .filter_map(|line| line.strip_prefix("content-security-policy: "));
            assert_eq!(policy.collect::<Vec<_>>(), [POLICY], "{path}");
        }
    });
}

#[test]
fn only_static_files_are_kept_and_checked_by_tag() {
    run(|addr, _| {
        for path in ["", "api/session"] {
            assert!(get(addr, path, HOST, LOGIN).contains("cache-control: no-store"));
        }
        for (path, mime) in FILES {
            let (first, body) = asset(addr, path, "");
            assert_eq!(status(&first), "200", "{path}");
            assert!(
                first.contains(&format!("content-type: {mime}\r\n")),
                "{path}"
            );
            assert!(first.contains("cache-control: no-cache\r\n"), "{path}");
            assert!(!first.contains("set-cookie:"));
            let tag = format!("\"{}\"", hex::encode(sha2::Sha256::digest(&body)));
            assert!(first.contains(&format!("etag: {tag}\r\n")));
            check_revalidation(addr, path, &tag, &body);
        }
    });
}

fn check_revalidation(addr: SocketAddr, path: &str, tag: &str, body: &[u8]) {
    let (known, empty) = asset(addr, path, &format!("If-None-Match: {tag}\r\n"));
    assert_eq!(status(&known), "304");
    assert_eq!(empty, [] as [u8; 0]);
    assert!(known.contains(&format!("etag: {tag}\r\n")));
    assert!(known.contains("cache-control: no-cache\r\n"));
    let (other, again) = asset(addr, path, "If-None-Match: \"old\"\r\n");
    assert_eq!(status(&other), "200");
    assert_eq!(again, body);
}

#[test]
fn home_screen_opens_the_root_in_standalone_mode() {
    run(|addr, _| {
        let html = get(addr, "pair", HOST, LOGIN);
        assert!(html.contains(r#"rel="manifest" href="/app.webmanifest""#));
        assert!(html.contains(r#"rel="apple-touch-icon" href="/h180.png""#));
        let manifest = get(addr, "app.webmanifest", HOST, LOGIN);
        assert_eq!(
            json_body(&manifest),
            json!({
                "name":"orch", "short_name":"orch", "id":"/", "start_url":"/", "scope":"/",
                "display":"standalone",
                "icons":[
                    {"src":"/h192.png","sizes":"192x192","type":"image/png"},
                    {"src":"/h512.png","sizes":"512x512","type":"image/png"}
                ]
            })
        );
    });
}

#[test]
fn icons_are_pngs_at_the_advertised_sizes() {
    run(|addr, _| {
        for size in [180_u32, 192, 512] {
            let (headers, body) = asset(addr, &format!("h{size}.png"), "");
            assert_eq!(status(&headers), "200");
            assert_eq!(&body[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(&body[16..20], size.to_be_bytes());
            assert_eq!(&body[20..24], size.to_be_bytes());
        }
    });
}

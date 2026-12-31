use super::*;

const PATHS: [&str; 3] = ["", "app.js", "app.css"];

#[test]
fn the_app_needs_the_right_host_and_login_and_keeps_the_csp() {
    run(|addr, _| {
        for path in PATHS {
            let answer = get(addr, path, HOST, LOGIN);
            assert_eq!(status(&answer), "200", "{path}");
            assert!(answer.contains("content-security-policy: default-src 'none';"));
            assert!(answer.contains("style-src 'self';") && !answer.contains("unsafe-inline"));
            assert_eq!(status(&get(addr, path, "wrong", LOGIN)), "403");
            assert_eq!(status(&get(addr, path, HOST, "")), "403");
        }
    });
}

#[test]
fn only_script_and_style_are_kept_and_checked_by_tag() {
    run(|addr, _| {
        assert!(get(addr, "", HOST, LOGIN).contains("cache-control: no-store"));
        for path in &PATHS[1..] {
            let first = get(addr, path, HOST, LOGIN);
            assert!(first.contains("cache-control: no-cache\r\n"), "{path}");
            let tag = first.split_once("etag: ").unwrap().1.lines().next();
            let known = format!("{LOGIN}If-None-Match: {}\r\n", tag.unwrap());
            assert_eq!(status(&get(addr, path, HOST, &known)), "304");
            let other = format!("{LOGIN}If-None-Match: \"old\"\r\n");
            assert_eq!(status(&get(addr, path, HOST, &other)), "200");
        }
    });
}

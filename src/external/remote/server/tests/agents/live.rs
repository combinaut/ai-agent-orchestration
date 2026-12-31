use super::{guards::badge_source, *};
use std::sync::atomic::{AtomicUsize, Ordering};

fn events(text: &str) -> Vec<(&str, Value)> {
    let frames = text.split("event: ").skip(1);
    let parts = frames.filter_map(|frame| frame.split_once("\ndata: "));
    parts
        .map(|(event, data)| {
            let line = data.lines().next().unwrap();
            (event, serde_json::from_str(line).unwrap())
        })
        .collect()
}

#[test]
fn one_stream_loads_all_four_screens_and_then_sends_only_the_changed_one() {
    let count = Arc::new(AtomicUsize::new(3));
    let source = badge_source(count.clone());
    run_multi(source, Duration::from_secs(30), move |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let mut stream = stream_request(addr, &browser.cookie, "/api/stream");
        let mut first = read_until(&mut stream, "event: machine\n");
        if !first.ends_with("\n\n") {
            first += &read_until(&mut stream, "\n\n");
        }
        let (names, data): (Vec<_>, Vec<_>) = events(&first).into_iter().unzip();
        assert_eq!(names, ["todo", "agents", "prs", "machine"]);
        assert_eq!(data[0]["omitted"], 3);
        assert_eq!(data[1]["coordinator"]["name"], "Coordinator");
        assert_eq!(data[2]["status"]["kind"], "Live");

        count.store(5, Ordering::Relaxed);
        let next = read_until(&mut stream, "\n\n");
        let (names, data): (Vec<_>, Vec<_>) = events(&next).into_iter().unzip();
        assert_eq!(names, ["todo"]);
        assert_eq!(data[0]["omitted"], 5);
    });
}

#[test]
fn the_app_and_the_page_share_one_stream_per_device() {
    let source = badge_source(Arc::new(AtomicUsize::new(0)));
    run_multi(source, Duration::from_secs(30), |addr, own| {
        assert_eq!(status(&Browser::open(addr).get("api/stream")), "401");
        let browser = Browser::signed_in(addr, own);
        let mut stream = stream_request(addr, &browser.cookie, "/api/stream");
        assert!(read_until(&mut stream, "event: todo").starts_with("HTTP/1.1 200"));
        assert_eq!(status(&browser.get("api/stream")), "429");
        assert_eq!(status(&browser.get("stream?screen=todo")), "429");
    });
}

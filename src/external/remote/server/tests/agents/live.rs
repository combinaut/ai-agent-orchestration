use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn counted_source(current: Arc<AtomicUsize>) -> MultiSource {
    Box::new(move |now, _| {
        let mut todo = crate::domain::remote::todo::empty(now);
        todo.omitted = current.load(Ordering::Relaxed);
        Collected {
            agents: Ok(sample_snapshot("Coordinator", now)),
            todo: Ok(todo),
            prs: Some(Ok(crate::domain::remote::prs::empty(now))),
            machine: Some(Ok(crate::domain::remote::machine::empty(now))),
        }
    })
}

fn events(text: &str) -> Vec<(&str, Value)> {
    let frames = text
        .split("event: ")
        .skip(1)
        .filter(|s| !s.starts_with("chat-lease"));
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
    let source = counted_source(count.clone());
    run_multi(source, Duration::from_secs(30), move |addr, own| {
        let browser = Browser::signed_in(addr, own);
        let mut stream = open_stream(addr, &browser.cookie);
        let first = read_while(&mut stream, |data| {
            !(data.contains("event: chat-lease\n") && data.ends_with("\n\n"))
        });
        let (names, data): (Vec<_>, Vec<_>) = events(&first).into_iter().unzip();
        assert_eq!(names, ["todo", "agents", "prs", "machine"]);
        assert_eq!(data[0]["omitted"], 3);
        assert_eq!(data[1]["coordinator"]["name"], "Coordinator");
        assert_eq!(data[2]["status"]["kind"], "Live");

        count.store(5, Ordering::Relaxed);
        let next = read_until(&mut stream, "event: todo");
        let (names, data): (Vec<_>, Vec<_>) = events(&next).into_iter().unzip();
        assert_eq!(names, ["todo"]);
        assert_eq!(data[0]["omitted"], 5);
    });
}

#[test]
fn a_device_has_one_stream_and_needs_a_session() {
    let source = counted_source(Arc::new(AtomicUsize::new(0)));
    run_multi(source, Duration::from_secs(30), |addr, own| {
        assert_eq!(status(&Browser::open(addr).get("api/stream")), "401");
        let browser = Browser::signed_in(addr, own);
        let mut stream = open_stream(addr, &browser.cookie);
        assert!(read_until(&mut stream, "event: todo").starts_with("HTTP/1.1 200"));
        assert_eq!(status(&browser.get("api/stream")), "429");
    });
}

#[test]
fn use_keeps_the_session_over_many_streams_and_a_stream_alone_does_not() {
    let source = counted_source(Arc::new(AtomicUsize::new(0)));
    run_multi(source, Duration::from_millis(150), |addr, own| {
        let mut browser = Browser::signed_in(addr, own);
        browser.reload();
        let sessions = || own.app.sessions.sessions().unwrap();
        let whole_stream = |cookie: &str| read_while(&mut open_stream(addr, cookie), |_| true);
        for _ in 0..5 {
            sessions().age(Duration::from_secs(240));
            assert_eq!(status(&browser.post_to("api/activity", &json!(0))), "200");
            let stream = whole_stream(&browser.cookie);
            assert!(stream.contains("event: agents\n"), "{stream}");
            assert!(!stream.contains("event: locked"), "{stream}");
        }
        for (seconds, answer) in [(150, "200"), (149, "200"), (1, "401")] {
            sessions().age(Duration::from_secs(seconds));
            assert_eq!(status(&whole_stream(&browser.cookie)), answer, "{seconds}");
        }
    });
}

use super::*;

#[test]
fn partial_search_preserves_requested_and_moved_heads() {
    let before = json!({"a":{"title":"A"},"b":{"title":"B"},"c":{"title":"C"}});
    let mut after = json!({});
    let mut lines = vec![];
    departures(
        |url| {
            let mut pr = json!({"url":url,"state":"OPEN","headRefOid":"new","myReviews":{"nodes":[{"commit":{"oid":"old"}}]}});
            if url == "a" {
                pr["myReviews"] = Value::Null;
                pr["reviewRequests"] = json!({"nodes":[{"requestedReviewer":{"login":"me"}}]});
            }
            Ok(watch::departure(&pr, "me", &Value::Null))
        },
        &before,
        &mut after,
        &mut lines,
    );
    assert_eq!(lines, Vec::<String>::new());
    for url in ["a", "b", "c"] {
        assert_eq!(after[url]["misses"], u8::from(url != "a"));
        assert_eq!(after[url]["title"], before[url]["title"]);
        assert!(watch::event(url, &after[url], &mut before[url].clone()).is_none());
    }
    departures(|_| panic!(), &after, &mut before.clone(), &mut lines);
}

#[test]
fn confirmed_departures_emit_once_and_read_errors_retain_state() {
    let before = json!({"a":{"title":"A"},"b":{"title":"B"},"c":{"title":"C"}});
    let mut after = json!({});
    let mut lines = vec![];
    departures(
        |url| match url {
            "a" => Ok(watch::departure(
                &json!({"state":"MERGED"}),
                "me",
                &Value::Null,
            )),
            "b" => Ok(watch::departure(
                &json!({"state":"OPEN","url":"b","headRefOid":"n","myReviews":{"nodes":[{"commit":{"oid":"m"}}]}}),
                "me",
                &json!({"b":{"heads":{"n":{"state":"done"}}}}),
            )),
            _ => Err(error("partial ledger")),
        },
        &before,
        &mut after,
        &mut lines,
    );
    assert_eq!(after, json!({"c":{"title":"C"}}));
    assert_eq!(lines[0], "merged: a — A");
    assert_eq!(lines[1], "cleared: b — B (no longer requesting you)");
    assert!(lines[2].contains("READFAIL") && lines[2].contains("partial ledger"));
    lines.clear();
    departures(|_| panic!(), &after, &mut after.clone(), &mut lines);
    assert_eq!(lines, Vec::<String>::new());
}

#[test]
fn ten_oldest_misses_are_probed() {
    let mut before = json!({});
    for i in 0..11 {
        before[i.to_string()] = json!({"misses":i.min(1)});
    }
    let mut after = json!({});
    let mut lines = vec![];
    let mut calls = 0;
    departures(
        |url| {
            assert_ne!(url, "0");
            calls += 1;
            Ok(None)
        },
        &before,
        &mut after,
        &mut lines,
    );
    assert_eq!(calls, 10);
    assert_eq!(after.as_object().unwrap().len(), 11);
    assert_eq!(after["0"]["misses"], 0);
    assert_eq!(after["10"]["misses"], 2);
    assert_eq!(lines, Vec::<String>::new());
}

#[test]
fn failed_output_replays_from_first_unprinted_event() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("log");
    let pos = temp.path().join("pos");
    fs::write(
        &path,
        "new: A\nnoise\nchanged: B\nnow: 2 actionable\nready: C",
    )
    .unwrap();
    let mut n = 0;
    let mut buf = [0; 7];
    assert!(
        forward(
            File::open(&path).unwrap(),
            0,
            &mut n,
            &pos,
            &mut io::Cursor::new(buf.as_mut_slice())
        )
        .is_err()
    );
    assert_eq!(&buf, b"new: A\n");
    let mut saved = fs::read_to_string(&pos).unwrap().trim().parse().unwrap();
    assert_eq!(saved, 2);
    let mut out = vec![];
    forward(File::open(&path).unwrap(), 0, &mut saved, &pos, &mut out).unwrap();
    assert_eq!(out, b"changed: B\nnow: 2 actionable\n");
    assert_eq!(saved, 4);
}

#[test]
fn five_search_misses_keep_confirmed_requests() {
    for who in [json!({"login":"me"}), json!({"slug":"team"})] {
        let pr = json!({"state":"OPEN","reviewRequests":{"nodes":[{"requestedReviewer":who}]}});
        let mut before = json!({"u":{"title":"T","requested":true}});
        let mut lines = vec![];
        for _ in 0..5 {
            let mut after = json!({});
            departures(
                |_| Ok(watch::departure(&pr, "me", &Value::Null)),
                &before,
                &mut after,
                &mut lines,
            );
            before = after;
        }
        assert!(lines.is_empty(), "{lines:?}");
        assert_eq!(before["u"]["requested"], true);
    }
}

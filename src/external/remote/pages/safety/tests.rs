use super::super::tests::{device, entry};
use super::*;

#[test]
fn capitalizes_shown_log_events_escapes_names_and_keeps_read_only_mac_hints() {
    let own = device(1, "<b>Phone</b>");
    let own_id = own.id;
    let glance = Glance {
        entries: vec![
            entry(3900, "signed in", Some(own_id.uuid().to_string())),
            entry(3600, "locked out", Some("gone".into())),
            entry(3000, "started", None),
        ],
        percent: 7,
        full: false,
    };
    let devices = [own, device(2, "Tablet")];
    let html = fragment(&devices, own_id, Some(&glance)).into_string();
    for expected in [
        "<h1>Safety</h1>",
        "Captured <time datetime=",
        "&lt;b&gt;Phone&lt;/b&gt;",
        "This device",
        "Signed in",
        "1970-01-01 01:05 UTC",
        "id=\"signout-status\"",
        "Locked out",
        "Started",
        "A removed device",
        "orch remote lock-out NAME",
        "orch remote off",
        "id=\"signout\"",
    ] {
        assert!(html.contains(expected), "missing {expected}");
    }
    assert!(!html.contains("<b>Phone</b>") && !html.contains("style="));
}

#[test]
fn distinguishes_empty_full_and_unreadable_log() {
    let own = device(1, "Phone");
    let own_id = own.id;
    let devices = [own];
    let empty = Glance {
        entries: vec![],
        percent: 0,
        full: false,
    };
    let empty_html = fragment(&devices, own_id, Some(&empty)).into_string();
    assert!(empty_html.contains("No events recorded") && !empty_html.contains("paused"));

    let full = Glance {
        entries: vec![],
        percent: 100,
        full: true,
    };
    assert!(
        fragment(&devices, own_id, Some(&full))
            .into_string()
            .contains("Sign-in and pairing are paused")
    );

    let unreadable = fragment(&devices, own_id, None).into_string();
    assert!(
        unreadable.contains("The log cannot be read") && !unreadable.contains("No events recorded")
    );
    assert!(
        detail_html(&devices, Some(&full))
            .into_string()
            .contains("100% of 32 MiB")
    );
}

#[test]
fn safety_json_uses_display_names_and_separates_log_states() {
    let devices = [device(1, "/home/hidden/<phone>")];
    let own = devices[0].id;
    let render =
        |log: Option<&Glance>| serde_json::to_value(data::Safety::new(&devices, own, log)).unwrap();
    assert!(render(None)["log"].is_null());
    let mut log = Glance {
        entries: vec![],
        percent: 0,
        full: false,
    };
    let empty = render(Some(&log));
    assert_eq!(empty["log"]["entries"], serde_json::json!([]));
    assert_eq!(empty["log"]["full"], false);
    log.full = true;
    log.entries = vec![
        entry(10, "signed in", Some(own.uuid().to_string())),
        entry(5, "locked out", Some("gone".into())),
    ];
    let full = render(Some(&log));
    assert_eq!(full["log"]["full"], true);
    assert_eq!(full["log"]["entries"][0]["device"], "<phone>");
    assert_eq!(full["log"]["entries"][1]["device"], "A removed device");
    let text = full.to_string();
    assert!(!text.contains(&own.uuid().to_string()) && !text.contains("hidden"));
}

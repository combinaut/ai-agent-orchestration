use super::*;
use crate::external::remote::{clock, log::Entry};

const SIGNED: Signed<'_> = Signed {
    csrf: "token",
    left: Duration::from_secs(9),
};

fn device(seed: u8, name: &str) -> Listed {
    Listed {
        name: name.parse().unwrap(),
        id: DeviceId::from_random([seed; 16]),
        paired: clock::utc(0).date(),
    }
}

#[test]
fn names_are_shown_as_text() {
    let device = device(1, "<b>\"me\"</b>");
    let page = devices(&SIGNED, &[device], DeviceId::from_random([2; 16])).into_string();
    assert!(page.contains("&lt;b&gt;&quot;me&quot;&lt;/b&gt;"), "{page}");
    assert!(!page.contains("<b>"));
    assert!(!page.contains("this device"));
}

#[test]
fn a_full_log_says_what_is_paused_and_what_to_do() {
    let glance = Glance {
        entries: vec![],
        percent: 100,
        full: true,
    };
    let page = log(&SIGNED, Some(&glance), &[]).into_string();
    for text in ["Sign-in and pairing are paused", "orch remote off"] {
        assert!(page.contains(text), "{text}: {page}");
    }
}

#[test]
fn log_entries_name_their_device() {
    let device = device(1, "iPhone");
    let entry = |id: Option<String>| Entry {
        time: clock::utc(3900),
        event: "signed in".into(),
        device: id,
    };
    let known = device.id.uuid().to_string();
    let glance = Glance {
        entries: vec![entry(Some(known)), entry(Some("gone".into())), entry(None)],
        percent: 7,
        full: false,
    };
    let page = log(&SIGNED, Some(&glance), &[device]).into_string();
    assert!(!page.contains("paused"), "{page}");
    for text in [
        "7% full",
        "<li>1970-01-01 01:05 signed in, iPhone</li>",
        "signed in, a removed device</li>",
        "signed in</li>",
    ] {
        assert!(page.contains(text), "{text}: {page}");
    }
}

#[test]
fn devices_and_log_share_stylesheet_and_tab_bar() {
    let dev = devices(&SIGNED, &[], DeviceId::from_random([1; 16])).into_string();
    assert!(dev.contains("href=\"/app.css\""), "{dev}");
    assert!(dev.contains("aria-label=\"Screens\""), "{dev}");
    assert!(
        dev.contains("href=\"/devices\" aria-current=\"page\""),
        "{dev}"
    );
    let log_page = log(&SIGNED, None, &[]).into_string();
    assert!(log_page.contains("href=\"/app.css\""), "{log_page}");
    assert!(log_page.contains("aria-label=\"Screens\""), "{log_page}");
    assert!(
        log_page.contains("href=\"/log\" aria-current=\"page\""),
        "{log_page}"
    );
}

use super::*;
use crate::{
    domain::remote::DeviceId,
    external::remote::{
        clock,
        devices::Listed,
        log::{Entry, Glance},
    },
};

const SIGNED: Signed<'_> = Signed {
    csrf: "token",
    left: Duration::from_secs(9),
};

pub(super) fn device(seed: u8, name: &str) -> Listed {
    Listed {
        name: name.parse().unwrap(),
        id: DeviceId::from_random([seed; 16]),
        paired: clock::utc(0).date(),
    }
}

pub(super) fn entry(secs: u64, event: &str, device: Option<String>) -> Entry {
    Entry {
        time: clock::utc(secs),
        event: event.into(),
        device,
    }
}

#[test]
fn safety_page_escapes_names_and_shares_stylesheet_and_tab_bar() {
    let dev = device(1, "<b>\"me\"</b>");
    let own = DeviceId::from_random([2; 16]);
    let html = safety::page(&SIGNED, &[dev], own, None, 3).into_string();
    assert!(html.contains("&lt;b&gt;&quot;me&quot;&lt;/b&gt;"), "{html}");
    assert!(!html.contains("<b>\"me\""));
    assert!(html.contains("href=\"/app.css\""));
    assert!(html.contains("aria-label=\"Screens\""));
    assert!(html.contains("href=\"/safety\" aria-current=\"page\""));
    assert!(html.contains("id=\"todo-badge\">3<"));
    let order: Vec<usize> = [
        "href=\"/todo\"",
        "href=\"/agents\"",
        "href=\"/prs\"",
        "href=\"/machine\"",
        "href=\"/safety\"",
    ]
    .into_iter()
    .map(|needle| html.find(needle).unwrap())
    .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
}

#[test]
fn safety_page_renders_full_log_and_capitalized_events() {
    let dev = device(1, "iPhone");
    let known = dev.id.uuid().to_string();
    let glance = Glance {
        entries: vec![
            entry(3900, "signed in", Some(known)),
            entry(3600, "signed out", Some("gone".into())),
        ],
        percent: 100,
        full: true,
    };
    let own = DeviceId::from_random([2; 16]);
    let html = safety::page(&SIGNED, &[dev], own, Some(&glance), 0).into_string();
    for text in [
        "100% full",
        "Sign-in and pairing are paused",
        "orch remote off",
        "Signed in",
        "iPhone",
        "Signed out",
        "A removed device",
        "id=\"todo-badge\" hidden",
    ] {
        assert!(html.contains(text), "missing {text}");
    }
}

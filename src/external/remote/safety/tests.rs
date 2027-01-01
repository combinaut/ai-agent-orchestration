use super::*;
use crate::external::remote::log::Entry;

fn device(seed: u8, name: &str) -> Listed {
    Listed {
        name: name.parse().unwrap(),
        id: DeviceId::from_random([seed; 16]),
        paired: clock::utc(0).date(),
    }
}

fn entry(secs: u64, event: &str, device: Option<String>) -> Entry {
    Entry {
        time: clock::utc(secs),
        event: event.into(),
        device,
    }
}

#[test]
fn safety_json_uses_display_names_and_separates_log_states() {
    let devices = [device(1, "/home/hidden/<phone>")];
    let own = devices[0].id;
    let render = |log: Option<&Glance>| {
        serde_json::to_value(Safety::new(&devices, own, Stay::default(), log)).unwrap()
    };
    assert!(render(None)["log"].is_null());
    let mut log = Glance {
        entries: vec![],
        percent: 0,
        full: false,
    };
    let empty = render(Some(&log));
    assert_eq!(empty["log"]["entries"], serde_json::json!([]));
    assert_eq!(empty["log"]["full"], false);
    assert_eq!(empty["stay"], "5 minutes");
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

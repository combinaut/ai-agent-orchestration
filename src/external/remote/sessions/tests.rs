use super::*;
use std::collections::HashMap;
use time::OffsetDateTime;

const NOW: Duration = Duration::from_secs(1000);

fn after(seconds: u64) -> Duration {
    NOW + Duration::from_secs(seconds)
}

fn id(seed: u8) -> DeviceId {
    DeviceId::from_random([seed; 16])
}

fn record(seed: Option<u8>) -> Record {
    let device = seed.map(|seed| (DEVICE.into(), serde_json::to_value(id(seed)).unwrap()));
    Record {
        id: Id::default(),
        data: device.into_iter().collect::<HashMap<_, _>>(),
        expiry_date: OffsetDateTime::UNIX_EPOCH,
    }
}

fn add(sessions: &mut Sessions, seed: Option<u8>, now: Duration) -> Option<Id> {
    let record = record(seed);
    let id = record.id;
    sessions.create(&record, now).then_some(id)
}

#[test]
fn only_activity_keeps_a_session() {
    let mut sessions = Sessions::default();
    let [read, used] = [1, 2].map(|seed| add(&mut sessions, Some(seed), NOW).unwrap());
    assert!(sessions.load(read, after(299)).is_some());
    assert_eq!(
        sessions.remaining(used, after(299)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(
        sessions.touch(used, after(299), Duration::ZERO),
        Some(Duration::from_secs(300))
    );
    assert!(sessions.load(read, after(300)).is_none());
    assert!(sessions.touch(read, after(300), Duration::ZERO).is_none());
    assert!(sessions.load(used, after(598)).is_some());
}

#[test]
fn use_of_one_device_keeps_no_other() {
    let mut sessions = Sessions::default();
    let [used, forgotten] = [1, 2].map(|seed| add(&mut sessions, Some(seed), NOW).unwrap());
    for minute in 1..=20 {
        let now = after(minute * 60);
        assert!(
            sessions.touch(used, now, Duration::ZERO).is_some(),
            "{minute}"
        );
        assert_eq!(sessions.load(forgotten, now).is_some(), minute < 5);
    }
    sessions.sweep(&[id(1), id(2)], after(1200));
    assert_eq!(sessions.signed_in(), 1);
}

#[test]
fn page_loads_leave_room_for_signed_in_sessions() {
    let mut sessions = Sessions::default();
    for n in 0..32 {
        assert_eq!(add(&mut sessions, None, NOW).is_some(), n < 16);
    }
    let kept = add(&mut sessions, Some(1), after(1)).unwrap();
    assert!(add(&mut sessions, None, after(300)).is_some());
    assert!(sessions.load(kept, after(300)).is_some());
}

#[test]
fn signed_in_sessions_are_limited() {
    let mut sessions = Sessions::default();
    for seed in 0..32 {
        let created = add(&mut sessions, Some(seed), NOW).is_some();
        assert_eq!(created, seed < 16);
    }
}

#[test]
fn third_session_of_a_device_ends_its_oldest() {
    let mut sessions = Sessions::default();
    let other = add(&mut sessions, Some(2), NOW).unwrap();
    let own = [0, 1, 2, 3].map(|n| add(&mut sessions, Some(1), after(n)).unwrap());
    let live = own.map(|id| sessions.load(id, after(4)).is_some());
    assert_eq!(live, [false, false, true, true]);
    assert!(sessions.load(other, after(4)).is_some());
}

#[test]
fn saving_needs_a_live_session_and_keeps_its_device() {
    let mut sessions = Sessions::default();
    let mut row = record(None);
    assert!(!sessions.save(&row, NOW));
    assert!(sessions.create(&row, NOW));
    row.data.insert("csrf".into(), "token".into());
    assert!(sessions.save(&row, NOW));
    assert_eq!(sessions.load(row.id, NOW).unwrap()["csrf"], "token");
    assert!(!sessions.save(&row, after(300)));
    row.data.extend(record(Some(1)).data);
    assert!(!sessions.save(&row, NOW));
}

#[test]
fn sweep_ends_sessions_of_devices_that_left() {
    let mut sessions = Sessions::default();
    let ids = [Some(1), Some(2), None].map(|seed| add(&mut sessions, seed, NOW).unwrap());
    let marks = [1, 2].map(|seed| sessions.mark(id(seed)).unwrap());
    sessions.sweep(&[id(2)], NOW);
    assert_ne!(sessions.mark(id(1)).unwrap(), marks[0]);
    assert_eq!(sessions.mark(id(2)).unwrap(), marks[1]);
    let live = ids.map(|id| sessions.load(id, NOW).is_some());
    assert_eq!(live, [false, true, true]);
}

#[test]
fn only_a_hash_of_the_id_is_held() {
    let mut sessions = Sessions::default();
    let id = add(&mut sessions, Some(1), NOW).unwrap();
    let kept = serde_json::to_string(&sessions.to_keep(NOW)).unwrap();
    let debug = format!("{sessions:?}{kept}");
    for secret in [
        id.to_string(),
        id.0.to_string(),
        hex::encode(id.0.to_le_bytes()),
    ] {
        assert!(!debug.contains(&secret), "{debug}");
    }
    assert!(!Key::of(id).same(&Key::of(Id(id.0 ^ 1))));
}

#[test]
fn cookie_and_file_are_renewed_once_per_hour() {
    let mut sessions = Sessions::default();
    let [phone, visitor] = [Some(1), None].map(|seed| add(&mut sessions, seed, NOW).unwrap());
    assert!(sessions.take_change());
    let mut renewed = Vec::new();
    for minute in 1..=125 {
        let now = after(minute * 60);
        sessions.touch(phone, now, Duration::ZERO).unwrap();
        sessions.renew(visitor, now);
        assert!(!sessions.takes_renewal(visitor, now));
        if sessions.takes_renewal(phone, now) {
            assert!(sessions.take_change());
            renewed.push(minute);
        }
    }
    assert_eq!(renewed, [60, 120]);
    assert!(!sessions.is_changed());
}

fn stay(name: &str) -> Stay {
    let values = [("ORCH_REMOTE_STAY_SIGNED_IN", name.into())];
    Stay::of(&values.into()).unwrap()
}

#[test]
fn a_changed_setting_shortens_at_once_and_lengthens_with_the_next_use() {
    const DAY: u64 = 86400;
    let mut sessions = Sessions::default();
    sessions.set_stay(stay("30 days"));
    let [phone, idle] = [1, 2].map(|seed| add(&mut sessions, Some(seed), NOW).unwrap());
    let now = after(DAY);
    sessions.touch(phone, now, Duration::ZERO).unwrap();
    sessions.set_stay(stay("1 hour"));
    let left = |seconds| Some(Duration::from_secs(seconds));
    assert_eq!(sessions.remaining(phone, now), left(3600));
    assert_eq!(sessions.remaining(idle, now), None);
    sessions.set_stay(stay("7 days"));
    assert_eq!(sessions.remaining(phone, now), left(3600));
    assert_eq!(sessions.touch(phone, now, Duration::ZERO), left(7 * DAY));
}

#[test]
fn a_longer_limit_renews_the_cookie_with_the_next_use() {
    let mut sessions = Sessions::default();
    let phone = add(&mut sessions, Some(1), NOW).unwrap();
    sessions.set_stay(stay("30 days"));
    assert!(!sessions.takes_renewal(phone, after(1)));
    sessions.touch(phone, after(1), Duration::ZERO).unwrap();
    assert!(sessions.takes_renewal(phone, after(1)));
    assert!(!sessions.takes_renewal(phone, after(2)));
}

#[test]
fn a_signed_out_browser_keeps_five_minutes_with_every_setting() {
    let mut sessions = Sessions::default();
    sessions.set_stay(stay("30 days"));
    let [id, unused] = [0; 2].map(|_| add(&mut sessions, None, NOW).unwrap());
    assert!(sessions.load(unused, after(300)).is_none());
    assert!(sessions.renew(id, after(10)));
    assert!(sessions.load(id, after(309)).is_some());
    assert!(sessions.load(id, after(310)).is_none());
}

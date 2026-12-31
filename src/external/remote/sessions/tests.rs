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
    sessions.create(record, now).then_some(id)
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
    assert!(sessions.create(row.clone(), NOW));
    row.data.insert("csrf".into(), "token".into());
    assert!(sessions.save(&row, NOW));
    assert_eq!(sessions.load(row.id, NOW).unwrap().data["csrf"], "token");
    assert!(!sessions.save(&row, after(300)));
    row.data.extend(record(Some(1)).data);
    assert!(!sessions.save(&row, NOW));
}

#[test]
fn sweep_ends_sessions_of_devices_that_left() {
    let mut sessions = Sessions::default();
    let ids = [Some(1), Some(2), None].map(|seed| add(&mut sessions, seed, NOW).unwrap());
    sessions.sweep(&[id(2)], NOW);
    let live = ids.map(|id| sessions.load(id, NOW).is_some());
    assert_eq!(live, [false, true, true]);
}

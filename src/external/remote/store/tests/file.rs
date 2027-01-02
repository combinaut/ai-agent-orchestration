//! What the file holds.
use super::*;
use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
};

#[test]
fn an_ended_session_is_out_of_the_file_at_once() {
    let mac = Mac::new();
    let store = mac.start();
    let [own, other] = [1, 2].map(|seed| sign_in(&store, seed));
    store.keep().unwrap();
    run(async { store.delete(&own).await.unwrap() });
    store.keep().unwrap();
    let next = mac.start();
    assert_eq!(left(&next, own), None);
    assert!(left(&next, other).is_some());
}

#[test]
fn an_unusable_file_signs_out_and_is_replaced() {
    let spoil: [fn(&PathBuf); 5] = [
        |file| fs::write(file, "{").unwrap(),
        |file| fs::write(file, " ".repeat(9000)).unwrap(),
        |file| fs::set_permissions(file, fs::Permissions::from_mode(0o644)).unwrap(),
        |file| fs::set_permissions(file, fs::Permissions::from_mode(0o000)).unwrap(),
        |file| {
            let text = fs::read_to_string(file).unwrap();
            fs::write(file, text.replace("\"version\":1", "\"version\":2")).unwrap();
        },
    ];
    for (n, spoil) in spoil.into_iter().enumerate() {
        let mac = Mac::new();
        mac.signed_in();
        spoil(&mac.file());
        let store = mac.start();
        assert_eq!(store.sessions().unwrap().signed_in(), 0, "{n}");
        let id = sign_in(&store, 1);
        store.keep().unwrap();
        assert_eq!(mac.file().metadata().unwrap().mode() & 0o777, 0o600);
        assert!(left(&mac.start(), id).is_some(), "{n}");
    }
}

#[test]
fn a_file_that_cannot_be_replaced_goes_away() {
    let mac = Mac::new();
    let store = mac.start();
    sign_in(&store, 1);
    store.keep().unwrap();
    let staged = mac.file().with_file_name("sessions.json.tmp");
    fs::create_dir(&staged).unwrap();
    store.close();
    assert!(!mac.file().exists());
    assert!(store.sessions().unwrap().is_changed());
    fs::remove_dir(staged).unwrap();
    store.keep().unwrap();
    assert!(mac.file().exists());
}

#[test]
fn all_sessions_fit_into_the_file_without_an_id() {
    let mac = Mac::new();
    let store = Store::open(mac.folder.clone(), stay("30 days"), &[]);
    let ids: Vec<_> = (0..16).map(|n| sign_in(&store, n / 2)).collect();
    for n in 0..8 {
        store.sessions().unwrap().mark(device(n)).unwrap();
    }
    store.close();
    let paired: Vec<_> = (0..8).map(device).collect();
    let next = Store::open(mac.folder.clone(), stay("30 days"), &paired);
    assert_eq!(next.sessions().unwrap().signed_in(), 16);
    let text = fs::read_to_string(mac.file()).unwrap();
    assert!(ids.iter().all(|id| !text.contains(&id.to_string())));
}

#[test]
fn the_mark_of_a_device_stays_over_a_restart_and_changes_with_a_sign_out() {
    let mac = Mac::new();
    let store = mac.start();
    sign_in(&store, 1);
    let mark = |store: &Store| store.sessions().unwrap().mark(device(1)).unwrap();
    let first = mark(&store);
    store.close();
    let next = mac.start();
    assert_eq!(mark(&next), first);
    next.sessions().unwrap().drop_mark(device(1));
    assert_ne!(mark(&next), first);
}

#[test]
fn a_damaged_mark_is_replaced_and_the_phone_stays_signed_in() {
    let good = "0f".repeat(16);
    let damaged = ["\"\"", "\"x\"", "7", "null", "[]", "{}"].map(String::from);
    let close =
        [&good[1..], &good.to_uppercase(), &good.replace('f', "g")].map(|m| format!("{m:?}"));
    for spoiled in damaged.into_iter().chain(close) {
        let mac = Mac::new();
        let store = mac.start();
        let id = sign_in(&store, 1);
        let first = store.sessions().unwrap().mark(device(1)).unwrap();
        store.close();
        let text = fs::read_to_string(mac.file()).unwrap();
        fs::write(mac.file(), text.replace(&format!("{first:?}"), &spoiled)).unwrap();
        let next = mac.start();
        assert!(left(&next, id).is_some(), "{spoiled}");
        let mark = next.sessions().unwrap().mark(device(1)).unwrap();
        assert_ne!(format!("{mark:?}"), spoiled);
        assert_eq!(mark.len(), 32, "{spoiled}");
    }
}

#[test]
fn a_file_without_marks_keeps_every_phone_signed_in() {
    let mac = Mac::new();
    let store = mac.start();
    let id = sign_in(&store, 1);
    store.close();
    assert!(!fs::read_to_string(mac.file()).unwrap().contains("mark"));
    let next = mac.start();
    assert!(left(&next, id).is_some());
    assert!(next.sessions().unwrap().mark(device(1)).is_ok());
}

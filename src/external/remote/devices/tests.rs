use super::*;
use crate::external::remote::phone::Phone;
use serde_json::{Value, json};
use std::{fs, io::Read, os::unix::fs::symlink};
use tempfile::TempDir;

const HOST: &str = "localhost";

pub(in crate::external::remote) fn device(seed: u8) -> Device {
    Device {
        id: DeviceId::from_random([seed; 16]),
        name: format!("Phone {seed}").parse().unwrap(),
        paired: 1,
        counter: 0,
        key: Phone::local(seed).passkey(),
    }
}

pub(in crate::external::remote) fn remove(file: &DeviceFile, name: &str) {
    file.change(|devices| {
        devices.retain(|device| device.name.as_str() != name);
        Ok(true)
    })
    .unwrap();
}

fn file(home: &TempDir) -> DeviceFile {
    let folder = Folder::open(home.path().join("remote")).unwrap();
    DeviceFile::new(folder, HOST.into())
}

fn names(devices: &[Device]) -> Vec<&str> {
    devices.iter().map(|device| device.name.as_str()).collect()
}

fn one_saved(home: &TempDir) -> (DeviceFile, Value) {
    let file = file(home);
    file.add(device(1), &[]).unwrap();
    let text = fs::read(file.folder.path(FILE)).unwrap();
    (file, serde_json::from_slice(&text).unwrap())
}

#[test]
fn devices_survive_a_restart() {
    let home = tempfile::tempdir().unwrap();
    assert!(file(&home).load().unwrap().is_empty());
    file(&home).add(device(1), &[]).unwrap();
    file(&home).add(device(2), &[]).unwrap();
    assert_eq!(names(&file(&home).load().unwrap()), ["Phone 1", "Phone 2"]);
}

#[test]
fn a_change_leaves_the_old_file_whole() {
    let home = tempfile::tempdir().unwrap();
    let (file, before) = one_saved(&home);
    let mut old = file.folder.open_or_create(FILE).unwrap();
    fs::write(file.folder.path("devices.json.tmp"), "half").unwrap();
    file.add(device(2), &[]).unwrap();
    let mut text = String::new();
    old.read_to_string(&mut text).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), before);
    assert_eq!(file.load().unwrap().len(), 2);
}

#[test]
fn eight_devices_are_the_limit() {
    let home = tempfile::tempdir().unwrap();
    let file = file(&home);
    for seed in 1..=16 {
        let added = file.add(device(seed), &[]);
        assert_eq!(added.is_ok(), seed <= 8, "{seed}");
        assert!(seed <= 8 || matches!(added, Err(Error::Full)));
    }
    assert_eq!(file.load().unwrap().len(), 8);
}

#[test]
fn a_name_or_key_is_paired_once() {
    let home = tempfile::tempdir().unwrap();
    let (file, _) = one_saved(&home);
    let same_name = Device {
        name: "PHONE 1".parse().unwrap(),
        ..device(2)
    };
    let same_key = Device {
        key: device(1).key,
        ..device(2)
    };
    for other in [same_name, same_key] {
        assert!(matches!(file.add(other, &[]), Err(Error::Duplicate)));
    }
}

#[test]
fn changed_content_is_refused_and_kept() {
    let home = tempfile::tempdir().unwrap();
    let (file, saved) = one_saved(&home);
    let first = &saved["devices"][0];
    for (key, value) in [
        ("version", json!(2)),
        ("host", json!("other.example.ts.net")),
        ("extra", json!(true)),
        ("devices", json!([first, first])),
        ("devices", json!(null)),
    ] {
        let mut changed = saved.clone();
        changed[key] = value;
        let text = changed.to_string();
        fs::write(file.folder.path(FILE), &text).unwrap();
        assert!(matches!(file.load(), Err(Error::Damaged(..))), "{key}");
        assert!(matches!(file.add(device(2), &[]), Err(Error::Damaged(..))));
        assert_eq!(fs::read_to_string(file.folder.path(FILE)).unwrap(), text);
    }
}

#[test]
fn torn_large_or_linked_file_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (file, saved) = one_saved(&home);
    let path = file.folder.path(FILE);
    let text = saved.to_string();
    let large = format!("{text}{}", " ".repeat(131_072));
    for bad in ["", &text[..text.len() / 2], &large] {
        fs::write(&path, bad).unwrap();
        assert!(matches!(file.load(), Err(Error::Damaged(..))));
    }
    let target = home.path().join("target");
    fs::write(&path, &text).unwrap();
    file.load().unwrap();
    fs::rename(&path, &target).unwrap();
    symlink(&target, &path).unwrap();
    assert!(matches!(file.load(), Err(Error::Damaged(..))));
}

#[test]
fn a_blocked_change_gives_up() {
    let home = tempfile::tempdir().unwrap();
    let (file, _) = one_saved(&home);
    let held = file.lock().unwrap();
    assert!(matches!(file.add(device(2), &[]), Err(Error::Busy)));
    drop(held);
    file.add(device(2), &[]).unwrap();
}

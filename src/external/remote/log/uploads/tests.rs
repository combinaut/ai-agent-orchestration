mod limits;
use super::*;
use crate::domain::remote::message::{MIB, allowance};
use crate::external::remote::log::MAX_PAGES;
use std::{fs, io::Write, os::unix::fs::MetadataExt};

fn key(n: u8) -> Key {
    Key {
        device: DeviceId::from_random([n; 16]),
        draft: "aa887766-1111-4000-8000-111111111111".into(),
        item: format!("bb887766-1111-4000-8000-{n:012}"),
    }
}

fn home() -> (tempfile::TempDir, Arc<Log>) {
    let dir = tempfile::tempdir().unwrap();
    let folder = Folder::open(dir.path().join("remote")).unwrap();
    (dir, Arc::new(Log::new(folder, MAX_PAGES)))
}

fn begin(log: &Arc<Log>, key: Key) -> Transfer {
    let start = log
        .start(key, Operation::Upload("a.pdf".into(), 3))
        .unwrap();
    let Start::Write(file) = start else { panic!() };
    file
}

fn ready(log: &Arc<Log>, key: Key) -> PathBuf {
    let file = begin(log, key);
    file.create().unwrap().write_all(b"abc").unwrap();
    file.close().unwrap();
    let path = file.path.clone();
    file.publish().unwrap();
    path
}

#[test]
fn reservations_cover_bytes_files_and_previews() {
    let free = 10_000 * MIB;
    for files in 0..256 {
        assert_eq!(
            allowance(files, 0, 1, free, true),
            match files {
                0..=126 => Some(true),
                127 => Some(false),
                _ => None,
            }
        );
    }
    for used in [0, 4095, 4096, 8192] {
        assert_eq!(
            allowance(0, used * MIB, MIB, free, false).is_some(),
            used < 4096
        );
    }
    for available in [0, 1024, 2048, 2049, 2051, 4096] {
        let expected = match available {
            0..=2048 => None,
            2049..=2050 => Some(false),
            _ => Some(true),
        };
        assert_eq!(allowance(0, 0, MIB, available * MIB, true), expected);
    }
}

#[test]
fn two_writers_and_one_per_device() {
    let (_home, log) = home();
    let first = begin(&log, key(1));
    let op = || Operation::Upload("a.pdf".into(), 3);
    assert!(matches!(log.start(key(1), op()), Err(Code::CONFLICT)));
    let mut other = key(1);
    other.item = key(2).item;
    assert!(matches!(
        log.start(other, op()),
        Err(Code::TOO_MANY_REQUESTS)
    ));
    let second = begin(&log, key(2));
    for i in 3..=4 {
        assert!(matches!(
            log.start(key(i), op()),
            Err(Code::TOO_MANY_REQUESTS)
        ));
    }
    log.start(key(1), Operation::Cancel).unwrap();
    assert!(first.cancelled());
    assert_eq!(first.publish(), Err(Code::CONFLICT));
    drop(second);
    drop(begin(&log, key(3)));
}

#[test]
fn restart_removes_partial_and_orphan_only() {
    let (_home, log) = home();
    let kept = ready(&log, key(1));
    let dir = kept.parent().unwrap();
    assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
    assert_eq!(kept.metadata().unwrap().mode() & 0o777, 0o600);
    let lost = dir.join(format!("{}.part", key(2).item));
    let orphan = lost.with_extension("heic.jpg");
    for path in [&lost, &orphan] {
        fs::write(path, b"partial").unwrap();
    }
    log.sweep(clock::seconds(), true).unwrap();
    assert!(!lost.exists() && !orphan.exists() && kept.exists());
    log.sweep(clock::seconds() + 7200, false).unwrap();
    assert!(!kept.exists());
    assert!(matches!(
        log.start(key(1), Operation::Check),
        Err(Code::NOT_FOUND)
    ));
}

fn message() -> ChatSend {
    ChatSend {
        lease: String::new(),
        epoch: 1,
        id: key(1).draft,
        text: String::new(),
        again: false,
        files: vec![key(1).item],
    }
}

#[test]
fn ordered_claim_outlives_cleanup_and_read() {
    let (_home, log) = home();
    let mut msg = message();
    let first = ready(&log, key(1));
    let mut other = key(1);
    other.item = key(2).item;
    let second = ready(&log, other.clone());
    msg.files.insert(0, other.item);
    let device = key(1).device;
    let now = clock::seconds();
    let retry = |body: &ChatSend, t| log.send(device, body, t, || panic!());
    log.send(device, &msg, now, || Ok(9)).unwrap();
    log.sweep(now + 7200, false).unwrap();
    let words = log.take(&msg.id, None, now + 7200).unwrap().unwrap();
    assert!(words.ends_with(&format!(
        "a.pdf\n{}\na.pdf\n{}",
        second.display(),
        first.display()
    )));
    log.sweep(now + 86401, false).unwrap();
    assert!(first.exists() && second.exists());
    log.sweep(now + 172_800, false).unwrap();
    assert!(!first.exists() && !second.exists());
    retry(&msg, now + 172_800).unwrap();
    msg.files.reverse();
    assert_eq!(retry(&msg, now + 172_800), Err(BAD));
}

#[test]
fn upload_directory_belongs_to_the_log_inside_a_worktree() {
    let (home, log) = home();
    std::fs::create_dir(home.path().join(".git")).unwrap();
    assert_eq!(
        log.directory().unwrap(),
        log.folder.path("uploads").canonicalize().unwrap()
    );
}

#[test]
fn upload_off_retains_only_taken_files_until_expiry() {
    let (_home, log) = home();
    let kept = ready(&log, key(1));
    let unsent = ready(&log, key(2));
    let part = kept.with_file_name(format!("{}.part", key(3).item));
    fs::write(&part, b"x").unwrap();
    let now = clock::seconds();
    log.send(key(1).device, &message(), now, || Ok(7)).unwrap();
    log.take(&message().id, None, now).unwrap().unwrap();
    let mut other = key(3);
    other.draft = key(4).item;
    let waiting = ready(&log, other.clone());
    let mut msg = message();
    msg.id = other.draft;
    msg.files = vec![other.item];
    log.send(other.device, &msg, now, || Ok(9)).unwrap();
    assert!(log.cancel_all().unwrap());
    assert!(!waiting.exists());
    assert!(kept.exists() && !unsent.exists() && !part.exists());
    log.take(&message().id, None, now + 86400).unwrap();
    assert!(!kept.exists());
}

#[test]
fn upload_expiry_removes_the_jpeg() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let jpg = PathBuf::from(format!("{}.jpg", path.display()));
    fs::write(&jpg, b"jpeg").unwrap();
    log.mailbox(|db| db.execute("UPDATE uploads SET preview=1", []))
        .unwrap();
    log.sweep(clock::seconds() + 3600, false).unwrap();
    assert!(!jpg.exists());
}

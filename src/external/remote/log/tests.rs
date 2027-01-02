mod mailbox;
use super::*;
use crate::domain::remote::DeviceId;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, sync::mpsc, thread};

type Entry = (String, Option<String>);

/// The events of the log in a state folder, oldest first.
pub(in crate::external::remote) fn events(folder: &Path) -> Vec<Entry> {
    let db = Connection::open(folder.join(FILE)).unwrap();
    let query = "SELECT event, device FROM events ORDER BY id";
    let mut rows = db.prepare(query).unwrap();
    let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    rows.unwrap().map(Result::unwrap).collect()
}

struct Home {
    _keep: tempfile::TempDir,
    path: PathBuf,
    log: Log,
}

fn home(max_pages: u32) -> Home {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("remote");
    let folder = Folder::open(path.clone()).unwrap();
    Home {
        _keep: home,
        path,
        log: Log::new(folder, max_pages),
    }
}

fn id() -> DeviceId {
    DeviceId::from_random([1; 16])
}

#[test]
fn events_keep_their_order_and_device_in_a_private_file() {
    let home = home(MAX_PAGES);
    let device = Some(id());
    for event in [
        Event::Started,
        Event::CodeMade,
        Event::PairingFailed,
        Event::Paired(id()),
        Event::SignInFailed(None),
        Event::SignInPaused(device),
        Event::SignedIn(id()),
        Event::SignedOut(id()),
    ] {
        home.log.write(event).unwrap();
    }
    let text = Some(id().uuid().to_string());
    let expected = [
        ("started", &None),
        ("code made", &None),
        ("pairing failed", &None),
        ("paired", &text),
        ("sign-in failed", &None),
        ("sign-in paused", &text),
        ("signed in", &text),
        ("signed out", &text),
    ];
    let expected = expected.map(|(name, device)| (name.to_owned(), device.clone()));
    assert_eq!(events(&home.path), expected);
    let mode = home.path.join(FILE).metadata().unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
}

#[test]
fn written_events_cannot_be_changed() {
    let home = home(MAX_PAGES);
    home.log.write(Event::Started).unwrap();
    let db = Connection::open(home.path.join(FILE)).unwrap();
    for change in ["UPDATE events SET event = 'x'", "DELETE FROM events"] {
        assert!(db.execute(change, []).is_err(), "{change}");
    }
    assert_eq!(events(&home.path).len(), 1);
}

#[test]
fn full_log_refuses_events_and_stays_small() {
    let home = home(11);
    let write = || home.log.write(Event::SignedIn(id())).is_ok();
    let written = (0..2000).take_while(|_| write()).count();
    assert!((100..1000).contains(&written), "{written}");
    for _ in 0..written {
        assert!(!write());
    }
    assert_eq!(events(&home.path).len(), written);
    let size = home.path.join(FILE).metadata().unwrap().len();
    assert!(size <= 11 * u64::from(PAGE_BYTES), "{size}");
}

#[test]
fn damaged_or_unknown_log_is_refused_and_kept() {
    let newer = home(MAX_PAGES);
    newer.log.write(Event::Started).unwrap();
    let path = newer.path.join(FILE);
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", VERSION + 1).unwrap();
    drop(db);
    for content in [fs::read(&path).unwrap(), b"no database, ".repeat(99)] {
        fs::write(&path, &content).unwrap();
        let error = newer.log.write(Event::Started).unwrap_err().to_string();
        assert!(error.contains("log.db"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), content);
    }
}

#[test]
fn a_look_refuses_what_a_write_refuses() {
    let home = home(MAX_PAGES);
    home.log.write(Event::Started).unwrap();
    let path = home.path.join(FILE);
    let share = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    let refused = || home.log.read().is_err() && home.log.write(Event::Started).is_err();
    share(0o644);
    assert!(refused(), "shared");
    share(0o600);
    let db = Connection::open(&path).unwrap();
    db.pragma_update(None, "user_version", VERSION + 1).unwrap();
    assert!(refused(), "newer");
    db.pragma_update(None, "user_version", VERSION).unwrap();
    assert!(home.log.read().is_ok());
    let real = home.path.join("real.db");
    fs::rename(&path, &real).unwrap();
    std::os::unix::fs::symlink(real, &path).unwrap();
    assert!(refused(), "linked");
}

#[test]
fn second_writer_waits_for_a_moment_only() {
    let home = home(MAX_PAGES);
    home.log.write(Event::Started).unwrap();
    let path = home.path.join(FILE);
    let (ready, locked) = mpsc::channel();
    let (release, wait) = mpsc::channel::<Duration>();
    let other = thread::spawn(move || {
        let db = Connection::open(path).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        ready.send(()).unwrap();
        thread::sleep(wait.recv().unwrap());
        db.execute_batch("COMMIT").unwrap();
    });
    locked.recv().unwrap();
    assert!(home.log.write(Event::CodeMade).is_err());
    release.send(Duration::from_millis(200)).unwrap();
    home.log.write(Event::PairingFailed).unwrap();
    other.join().unwrap();
    assert_eq!(events(&home.path).len(), 2);
}

#[test]
fn a_look_shows_the_newest_events_and_the_fill_level() {
    let home = home(11);
    home.log.write(Event::Started).unwrap();
    let first = home.log.read().unwrap();
    assert_eq!(first.entries.len(), 1);
    assert!((1..100).contains(&first.percent), "{}", first.percent);
    assert!(!first.full);
    let write = || home.log.write(Event::SignedIn(id())).is_ok();
    assert!((0..2000).any(|_| !write()));
    let full = home.log.read().unwrap();
    assert_eq!((full.entries.len(), full.percent), (50, 100));
    assert!(full.full);
    assert!(!write());
    let age = OffsetDateTime::now_utc() - full.entries[0].time;
    assert!(age.whole_seconds() < 60);
}

#[test]
fn a_look_starts_with_the_last_event() {
    let home = home(MAX_PAGES);
    home.log.write(Event::SignedIn(id())).unwrap();
    home.log.write(Event::Stopped).unwrap();
    let entries = home.log.read().unwrap().entries;
    let shown = entries.into_iter().map(|one| (one.event, one.device));
    let device = Some(id().uuid().to_string());
    let expected = [("stopped".into(), None), ("signed in".into(), device)];
    assert_eq!(shown.collect::<Vec<_>>(), expected);
}

#[test]
fn a_broken_log_shows_nothing() {
    let home = home(MAX_PAGES);
    home.log.write(Event::Started).unwrap();
    fs::write(home.path.join(FILE), b"no database, ".repeat(99)).unwrap();
    assert!(home.log.read().is_err());
}

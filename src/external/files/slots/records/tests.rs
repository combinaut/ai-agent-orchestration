use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::Duration;

use super::super::{LockAttempt, fixture::Folder};
use super::*;
use crate::domain::slots::{Note, PidField};

#[test]
fn slot_publication_never_overwrites_a_competitor() {
    let f = Folder::new();
    let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
        panic!()
    };
    fs::write(f.path("a-job"), "42").unwrap();
    let name = "a-job".parse().unwrap();
    assert!(f.files.publish(&lock, &name, ProcessId::own()).is_err());
    assert_eq!(fs::read_to_string(f.path("a-job")).unwrap(), "42");
}

#[test]
fn slot_is_saved_and_removed_with_its_details() {
    let folder = Folder::new();
    let name: SlotName = "a-job".parse().unwrap();
    let pid = ProcessId::new(12).unwrap();
    folder.files.save_note(&name, &Note::new("unit tests"));
    assert!(folder.files.save_start(&name, pid, "7.5"));
    let Ok(LockAttempt::Acquired(lock)) = folder.lock_after(Duration::ZERO) else {
        panic!()
    };
    let file = folder.files.publish(&lock, &name, pid).unwrap().unwrap();

    assert_eq!(fs::read_to_string(folder.path("a-job")).unwrap(), "12\n");
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert!(folder.files.owns(&name, pid, &file));
    check_details(&folder.files, &name, pid);
    folder.files.remove(name.as_ref()).unwrap();
    assert!(matches!(folder.files.occupant(&name), Occupant::Nobody));
    assert!(!folder.path(".notes/a-job").exists());
    assert!(!folder.path(".ids/a-job").exists());
}

fn check_details(files: &SlotFolder, name: &SlotName, pid: ProcessId) {
    let entries = files.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        files.read_note(&entries[0].name).as_deref(),
        Some("unit tests")
    );
    let saved = files.saved_start(name).unwrap();
    assert_eq!(saved.pid, PidField::Valid(pid));
    assert_eq!(saved.start, "7.5");
}

#[test]
fn failed_reads_reserve_only_regular_files_that_still_exist() {
    let f = Folder::new();
    let path = f.path("a-job");
    let modified = |error| unreadable_modified(&path, error);
    assert_eq!(modified(ErrorKind::PermissionDenied), None);
    fs::create_dir(&path).unwrap();
    assert_eq!(modified(ErrorKind::PermissionDenied), None);
    fs::remove_dir(&path).unwrap();
    fs::write(&path, "12").unwrap();
    assert_eq!(modified(ErrorKind::NotFound), None);
    assert_eq!(modified(ErrorKind::InvalidData), None);
    assert_eq!(
        modified(ErrorKind::PermissionDenied),
        Some(path.metadata().unwrap().modified().unwrap())
    );
}

#[test]
fn linked_notes_and_identities_are_ignored() {
    let f = Folder::new();
    for dir in [".notes", ".ids"] {
        fs::create_dir(f.path(dir)).unwrap();
        symlink(f.path("a-job"), f.path(&format!("{dir}/a-job"))).unwrap();
    }
    fs::write(f.path("a-job"), "12 34").unwrap();
    assert!(f.files.read_note(OsStr::new("a-job")).is_none());
    assert!(f.files.saved_start(&"a-job".parse().unwrap()).is_none());
}

#[test]
fn removed_link_keeps_its_target() {
    let folder = Folder::new();
    let target = tempfile::NamedTempFile::new().unwrap();
    symlink(target.path(), folder.path("a-link")).unwrap();
    symlink("nowhere", folder.path("a-dangling")).unwrap();
    let occupant = |name: &str| folder.files.occupant(&name.parse().unwrap());
    assert!(matches!(
        occupant("a-link"),
        Occupant::Slot(Entry::Readable { is_link: true, .. })
    ));
    assert!(matches!(occupant("a-dangling"), Occupant::DanglingLink));
    folder.files.remove(OsStr::new("a-link")).unwrap();
    assert!(target.path().exists());
}

#[test]
fn vanished_before_open() {
    let f = Folder::new();
    fs::write(f.path("a-job"), "42").unwrap();
    let entry = fs::read_dir(f.dir.path()).unwrap().next().unwrap();
    fs::remove_file(f.path("a-job")).unwrap();
    assert!(f.files.visible_entry(entry).unwrap().is_none());
}

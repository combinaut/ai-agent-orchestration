use crate::domain::slots::ProcessId;
use std::thread;

use std::os::unix::fs::{PermissionsExt, symlink};

use super::super::fixture::{DEAD, Folder};
use super::*;
use crate::external::machine::Machine;

#[test]
fn lock_is_exclusive_until_dropped() {
    let folder = Folder::new();
    let exclusive = folder.files.exclusive().unwrap().unwrap();
    let _inherited = exclusive.duplicate();
    let Ok(LockAttempt::Acquired(lock)) =
        folder.files.acquire(SystemTime::now(), &Machine, exclusive)
    else {
        panic!("the first attempt gets the lock");
    };
    let pid = fs::read_to_string(folder.path(".lock/pid")).unwrap();
    assert_eq!(pid, format!("{}\n", std::process::id()));
    assert!(folder.is_locked_after(Duration::from_hours(1)));
    drop(lock);
    assert!(!folder.path(".lock").exists());
    assert!(matches!(
        folder.lock_after(Duration::ZERO),
        Ok(LockAttempt::Acquired(_))
    ));
}

#[test]
fn kernel_lock_requires_a_regular_file() {
    let f = Folder::new();
    let path = f.path(".lock.rust");
    fs::write(f.path("target"), "").unwrap();
    symlink(f.path("target"), &path).unwrap();
    assert!(f.files.exclusive().is_err());
    fs::remove_file(&path).unwrap();
    fs::create_dir(path).unwrap();
    assert!(f.files.exclusive().is_err());
}

#[test]
fn read_only_kernel_lock_still_excludes_contenders() {
    let f = Folder::new();
    let path = f.path(".lock.rust");
    fs::write(&path, "").unwrap();
    fs::set_permissions(path, PermissionsExt::from_mode(0o444)).unwrap();
    let _lock = f.files.exclusive().unwrap().unwrap();
    assert!(f.files.exclusive().unwrap().is_none());
}

#[test]
fn unsupported_rename_names_the_required_feature() {
    let f = Folder::new();
    for errno in [Errno::NOTSUP, Errno::OPNOTSUPP, Errno::NOSYS, Errno::INVAL] {
        let Err(error) = f.files.rename_failure(errno) else {
            panic!()
        };
        assert_eq!(error.exit_code(), 73);
        assert!(error.to_string().contains("no-replace rename"));
    }
}

#[test]
fn lock_of_a_dead_holder_is_taken_over() {
    let folder = Folder::new();
    folder.add_lock(DEAD);
    assert!(!folder.is_locked_after(Duration::ZERO));
    assert!(!folder.path(".lock").exists());
}

#[test]
fn lock_without_a_holder_is_taken_over_when_old() {
    let folder = Folder::new();
    fs::create_dir(folder.path(".lock")).unwrap();
    assert!(folder.is_locked_after(Duration::from_secs(20)));
    assert!(matches!(
        folder.lock_after(Duration::from_secs(40)),
        Ok(LockAttempt::Acquired(_))
    ));
}

#[test]
fn only_one_process_clears_a_dead_lock() {
    let folder = Folder::new();
    folder.add_lock(DEAD);
    fs::create_dir(folder.path(".lock-reclaim")).unwrap();
    assert!(folder.is_locked_after(Duration::from_secs(20)));
    assert!(!folder.is_locked_after(Duration::from_secs(40)));
}

#[test]
fn stale_observer_excludes_a_second_reclaimer_through_publication() {
    let f = Folder::new();
    let path = f.path(".lock");
    fs::create_dir(&path).unwrap();
    let now = fs::metadata(path).unwrap().modified().unwrap() + Duration::from_secs(40);
    let observer = f.files.exclusive().unwrap().unwrap();
    assert!(age(&f.path(".lock"), now).unwrap() > LOCK_MAX_AGE);
    let contender = SlotFolder::new(f.dir.path().to_owned());
    let busy = || {
        thread::scope(|scope| {
            scope
                .spawn(|| matches!(contender.try_lock(now, &Machine), Ok(LockAttempt::Busy)))
                .join()
                .unwrap()
        })
    };
    assert!(busy());
    let Ok(LockAttempt::Acquired(lock)) = f.files.acquire(now, &Machine, observer) else {
        panic!()
    };
    assert!(lock.held());
    fs::rename(f.path(".lock"), f.path(".lost")).unwrap();
    assert!(busy());
    let name = "a-job".parse().unwrap();
    assert!(
        f.files
            .publish(&lock, &name, ProcessId::own())
            .unwrap()
            .is_none()
    );
    drop(lock);
    assert!(!f.is_locked_after(Duration::ZERO));
}

#[test]
fn publication_never_replaces_an_empty_folder() {
    let f = Folder::new();
    fs::create_dir(f.path(".lock")).unwrap();
    let result = f.files.own_lock(
        f.path(".lock"),
        SystemTime::now(),
        f.files.exclusive().unwrap().unwrap(),
    );
    assert!(matches!(result, Ok(LockAttempt::Busy)));
    assert!(!f.path(".lock/pid").exists());
}

#[test]
fn reclaim_checks_directory_owner_and_age_again() {
    let f = Folder::new();
    f.add_lock("");
    let lock = f.path(".lock");
    let original = File::open(&lock).unwrap();
    let owner = LockOwner::read(&lock);
    let now = SystemTime::now();
    let old = now + Duration::from_secs(40);
    fs::create_dir(f.path(&format!(".lock.stale.{}", std::process::id()))).unwrap();
    let reclaim = |time| SlotFolder::reclaim(&lock, &original, &owner, time, &Machine).unwrap();
    assert!(!reclaim(now));
    fs::write(lock.join("started"), "2").unwrap();
    assert!(!reclaim(old));
    fs::rename(&lock, f.path(".previous")).unwrap();
    f.add_lock("");
    assert!(!reclaim(old));
}

#[test]
fn file_in_place_of_a_lock_is_reported() {
    for name in [".lock", ".lock-reclaim"] {
        let folder = Folder::new();
        if name == ".lock-reclaim" {
            folder.add_lock(DEAD);
        }
        fs::write(folder.path(name), "").unwrap();
        let Ok(LockAttempt::NotAFolder(path)) = folder.lock_after(Duration::ZERO) else {
            panic!("{name} is no folder");
        };
        assert_eq!(path, folder.path(name));
    }
}

#[test]
fn read_only_folder_is_reported_at_once() {
    let folder = Folder::new();
    fs::set_permissions(folder.dir.path(), PermissionsExt::from_mode(0o500)).unwrap();
    let error = folder.lock_after(Duration::ZERO).err().unwrap();
    fs::set_permissions(folder.dir.path(), PermissionsExt::from_mode(0o700)).unwrap();
    assert_eq!(error.exit_code(), 73);
    assert!(
        error
            .to_string()
            .ends_with("(sandbox?); run this command escalated")
    );
}

#[test]
fn empty_owner_reclaim_preserves_a_fresh_owner() {
    let f = Folder::new();
    let lock = f.path(".lock");
    fs::create_dir(&lock).unwrap();
    let original = File::open(&lock).unwrap();
    let empty = LockOwner::read(&lock);
    fs::rename(&lock, f.path(".released")).unwrap();
    let pid = std::process::id().to_string();
    f.add_lock(&pid);
    let now = SystemTime::now() + Duration::from_secs(40);
    assert!(!SlotFolder::reclaim(&lock, &original, &empty, now, &Machine).unwrap());
    assert_eq!(fs::read_to_string(lock.join("pid")).unwrap(), pid);
    assert_eq!(fs::read_to_string(lock.join("started")).unwrap(), "1\n");
}

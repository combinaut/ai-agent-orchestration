use std::time::Duration;

use super::super::{
    LockAttempt,
    fixture::{DEAD, Folder},
};
use super::*;

#[test]
fn release_requires_an_unused_destination() {
    let f = Folder::new();
    let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
        panic!()
    };
    fs::create_dir(f.path(&format!(".lock.stale.{}", std::process::id()))).unwrap();
    drop(lock);
    assert!(f.path(".lock/pid").exists());
}

#[test]
fn release_preserves_a_lock_swapped_during_rename() {
    let f = Folder::new();
    let path = f.path(".lock");
    f.add_lock(DEAD);
    let directory = File::open(&path).unwrap();
    let owner = LockOwner::read(&path);
    fs::rename(&path, f.path(".previous")).unwrap();
    f.add_lock(DEAD);
    assert!(!clear(&path, &directory, &owner).unwrap());
    let replacement = File::open(&path).unwrap();
    fs::write(path.join("started"), "2").unwrap();
    assert!(!clear(&path, &replacement, &owner).unwrap());
    assert_eq!(fs::read_to_string(path.join("started")).unwrap(), "2");
}

#[test]
fn drop_leaves_a_different_directory_with_identical_owner() {
    let f = Folder::new();
    let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
        panic!()
    };
    fs::rename(f.path(".lock"), f.path(".displaced")).unwrap();
    f.add_lock(&lock.owner.pid.to_string());
    fs::write(f.path(".lock/started"), &lock.owner.started).unwrap();
    assert!(!lock.held());
    drop(lock);
    assert!(f.path(".lock/pid").exists());
}

#[test]
fn drop_leaves_a_replacement_owner_alone() {
    let f = Folder::new();
    let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
        panic!()
    };
    fs::write(f.path(".lock/started"), "changed").unwrap();
    assert!(!lock.held());
    drop(lock);
    assert!(f.path(".lock/pid").exists());
}

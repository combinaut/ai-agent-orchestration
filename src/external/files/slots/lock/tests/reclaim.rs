use super::*;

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

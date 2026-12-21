use super::*;

fn lookup(repo: &mut Repository) -> Option<Inputs> {
    repo.remote = "https://secret@github.com/test/repo.git".into();
    Inputs::capture(std::collections::BTreeSet::new())
}

fn key(root: &Path, branch: &str) -> Key {
    Key::new(root, &root.join("config"), root, branch)
}

#[test]
fn hits_invalidation_and_contention() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let mut repo = Repository::default();
    let first = key(root, "");
    first.resolve(&mut repo, lookup);
    assert!(!publish::read(&first.path).unwrap().contains("secret"));
    repo.remote.clear();
    key(root, "").resolve(&mut repo, |_| panic!("warm cache"));
    assert_eq!(repo.remote, "https://github.com/test/repo");
    fs::write(root.join("config"), "changed").unwrap();
    repo.remote.clear();
    let lock = key(root, "").lock().unwrap();
    for _ in 0..300 {
        key(root, "").resolve(&mut repo, |_| panic!("busy"));
    }
    assert_eq!(repo.remote, "");
    drop(lock);
    key(root, "").resolve(&mut repo, lookup);
    assert!(repo.remote.contains("secret"));
    assert!(key(root, "topic").hit(&mut repo).is_none());
}

#[test]
fn expiry_and_location() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let mut repo = Repository::default();
    let key = key(root, "");
    key.resolve(&mut repo, lookup);
    assert!(key.path.starts_with(root.join(".claude")));
    let file = fs::File::options().write(true).open(&key.path).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(29))
        .unwrap();
    assert!(key.hit(&mut repo).is_some());
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(31))
        .unwrap();
    assert!(key.hit(&mut repo).is_none());
}

#[test]
fn failed_lookup_retries_immediately() {
    let home = tempfile::tempdir().unwrap();
    let key = key(home.path(), "");
    let mut repo = Repository::default();
    key.resolve(&mut repo, |_| None);
    assert!(!key.path.exists());
    key.resolve(&mut repo, lookup);
    assert!(repo.remote.contains("secret"));
}

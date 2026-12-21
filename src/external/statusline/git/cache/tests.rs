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

#[test]
fn exact_size_limit_for_reads_and_writes() {
    let home = tempfile::tempdir().unwrap();
    let key = key(home.path(), "");
    let mut repo = Repository::default();
    let files = lookup(&mut repo).unwrap();
    key.save(&repo, &files);
    let base = fs::read(&key.path).unwrap().len();
    repo.upstream = "a".repeat(8192 - base);
    key.save(&repo, &files);
    let exact = fs::read(&key.path).unwrap();
    assert_eq!(exact.len(), 8192);
    assert!(key.hit(&mut repo).is_some());
    repo.upstream.push('b');
    key.save(&repo, &files);
    assert_eq!(fs::read(&key.path).unwrap(), exact);
    let mut oversized = exact;
    oversized.push(b' ');
    fs::write(&key.path, oversized).unwrap();
    assert!(key.hit(&mut repo).is_none());
}

#[test]
fn stale_inputs_prevent_publication_and_hits() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let key = key(root, "");
    let mut repo = Repository::default();
    let included = root.join("included");
    let files = Inputs::capture([included.clone()].into()).unwrap();
    key.save(&repo, &files);
    assert!(key.hit(&mut repo).is_some());
    fs::write(included, "changed").unwrap();
    assert!(key.hit(&mut repo).is_none());
    let saved = fs::read(&key.path).unwrap();
    repo.upstream = "new".into();
    key.save(&repo, &files);
    assert_eq!(fs::read(&key.path).unwrap(), saved);
    fs::write(root.join("config"), "changed").unwrap();
    key.save(
        &repo,
        &Inputs::capture(std::collections::BTreeSet::new()).unwrap(),
    );
    assert_eq!(fs::read(&key.path).unwrap(), saved);
}

#[test]
fn unavailable_lock_directory_allows_live_lookup() {
    let home = tempfile::tempdir().unwrap();
    fs::write(home.path().join(".claude"), "").unwrap();
    let mut repo = Repository::default();
    key(home.path(), "").resolve(&mut repo, lookup);
    assert!(repo.remote.contains("secret"));
}

#[test]
fn eight_buckets_reject_colliding_keys() {
    let home = tempfile::tempdir().unwrap();
    let mut buckets = std::collections::BTreeMap::new();
    for n in 0..300 {
        let k = key(home.path(), &n.to_string());
        assert!(
            k.path
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .parse::<u8>()
                .unwrap()
                < 8
        );
        buckets.entry(k.path.clone()).or_insert(k);
    }
    assert_eq!(buckets.len(), 8);
    let mut repo = Repository::default();
    for k in buckets.values() {
        k.resolve(&mut repo, lookup);
    }
    assert!(key(home.path(), "different").hit(&mut repo).is_none());
    let locks: Vec<_> = buckets.values().map(|k| k.lock().unwrap()).collect();
    key(home.path(), "different").resolve(&mut repo, |_| panic!("busy"));
    assert_eq!(locks.len(), 8);
}

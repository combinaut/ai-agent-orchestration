use super::*;

#[test]
fn names_and_linked_worktree() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let tree = root.join("feature");
    let common = root.join("shop/.git");
    let dir = common.join("worktrees/feature");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir(&tree).unwrap();
    let path = tree.to_str().unwrap();
    assert_eq!(repository(path, None).name, "feature");
    std::fs::write(tree.join(".git"), "gitdir: ../shop/.git/worktrees/feature").unwrap();
    std::fs::write(dir.join("HEAD"), "ref: refs/heads/topic\n").unwrap();
    std::fs::write(dir.join("commondir"), "../..").unwrap();
    let repo = repository(path, None);
    assert_eq!(repo.name, "shop");
    assert_eq!(repo.tree, "feature");
    assert_eq!(repo.branch, "topic");
}

#[test]
fn no_remote_is_a_hit_until_config_changes() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let path = root.to_str().unwrap();
    let dir = root.join(".git");
    let config = dir.join("config");
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", &root)
            .current_dir(&root)
            .args(["init", "-q", "-b", "topic"])
            .status()
            .unwrap()
            .success()
    );
    let repo = repository(path, Some(&root));
    assert_eq!(repo.remote, "");
    let key = cache::Key::new(&root, &config, &dir, "topic");
    key.resolve(&mut Repository::default(), |_| {
        panic!("repeated Git lookup")
    });
    std::fs::write(
        &config,
        "[remote \"origin\"]\nurl = https://github.com/test/shop.git\n",
    )
    .unwrap();
    assert_eq!(
        repository(path, Some(&root)).remote,
        "https://github.com/test/shop.git"
    );
}

#[test]
fn each_git_call_gets_one_second() {
    let start = Instant::now();
    assert_eq!(
        deadline(start).duration_since(start),
        Duration::from_millis(1000)
    );
}

#[test]
fn tracking_remote_or_origin() {
    assert_eq!(
        upstream("mirror|refs/heads/dev"),
        ("mirror", "refs/heads/dev")
    );
    assert_eq!(upstream(".|refs/heads/dev"), ("origin", ""));
    assert_eq!(upstream("|"), ("origin", ""));
}

#[test]
fn legacy_remote_files_require_live_lookup() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let config = root.join("config");
    let branches = root.join("branches");
    std::fs::create_dir(&branches).unwrap();
    assert!(!legacy_remotes(&config));
    std::fs::write(branches.join("origin"), "https://github.com/test/shop").unwrap();
    assert!(legacy_remotes(&config));
    let other = root.join("repo/remotes");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("upstream"), "URL: https://github.com/test/shop").unwrap();
    assert!(legacy_remotes(&root.join("repo/config")));
}

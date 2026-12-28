use super::*;
use std::{fs, process::Command};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn seed(root: &Path) {
    git(root, &["init", "-q"]);
    git(
        root,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            "seed",
        ],
    );
    git(root, &["worktree", "add", "--detach", "parent/missing"]);
    git(root, &["worktree", "add", "--detach", "locked"]);
    git(root, &["worktree", "lock", "locked"]);
    git(root, &["worktree", "add", "--detach", "live"]);
    fs::remove_dir_all(root.join("parent")).unwrap();
    fs::remove_dir_all(root.join("locked")).unwrap();
}

#[test]
fn duplicate_live_path_blocks_pruning_the_clone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    seed(root);
    let records = root.join(".git/worktrees");
    let duplicate = records.join("duplicate");
    fs::create_dir(&duplicate).unwrap();
    for name in ["HEAD", "commondir", "gitdir"] {
        fs::copy(records.join("live").join(name), duplicate.join(name)).unwrap();
    }
    let mut ctx = Context::new(Probes::default());
    ctx.state = root.join("state");
    ctx.clone = root.to_owned();
    let finding = ctx.worktrees();
    assert!(finding.cleanup.is_empty());
    assert!(finding.needs_you[0].contains("twice"));
    assert!(prune_in(&ctx, root.to_str().unwrap(), "").is_err());
    assert!(records.join("live/gitdir").is_file());
    assert!(records.join("missing/gitdir").is_file());
}

#[test]
fn prune_preserves_live_and_locked_worktrees() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    seed(root);
    let mut ctx = Context::new(Probes::default());
    ctx.state = root.join("state");
    ctx.clone = root.to_owned();
    let clone = root.to_str().unwrap();
    let Prune {
        count, fingerprint, ..
    } = ctx.prunable(clone).unwrap();
    assert_eq!(count, 1);
    assert!(prune_in(&ctx, clone, "old").is_err());
    prune_in(&ctx, clone, &fingerprint).unwrap();
    assert_eq!(ctx.prunable(clone).unwrap().count, 0);
    assert!(root.join(".git/worktrees/locked/locked").is_file());
    assert!(root.join("live/.git").is_file());
}
#[test]
fn files_deleted_from_worktrees_leave_folders_and_user_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    seed(&root);
    for name in ["empty", "kept"] {
        git(&root, &["worktree", "add", "--detach", name]);
        fs::remove_file(root.join(name).join(".git")).unwrap();
    }
    fs::write(root.join("kept/note"), "keep me").unwrap();
    let mut ctx = Context::new(Probes::default());
    ctx.state = root.join("state");
    ctx.clone = root.clone();
    let clone = root.to_str().unwrap();
    let plan = ctx.prunable(clone).unwrap();
    assert_eq!(plan.count, 3);
    prune_in(&ctx, clone, &plan.fingerprint).unwrap();
    assert!(root.join("empty").is_dir());
    assert_eq!(
        fs::read_to_string(root.join("kept/note")).unwrap(),
        "keep me"
    );
    assert!(!root.join(".git/worktrees/empty").exists());
    assert!(!root.join(".git/worktrees/kept").exists());
}

#[test]
fn bad_clone_does_not_hide_another_clones_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    seed(root);
    let mut ctx = Context::new(Probes::default());
    ctx.state = root.join("state");
    ctx.clone = root.join("");
    let bad_dir = tempfile::tempdir().unwrap();
    let bad = bad_dir.path().join("bad");
    fs::create_dir_all(&bad).unwrap();
    let state = ctx.state.join("open-work");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("open-work.json"),
        serde_json::json!({"clones":[bad,root]}).to_string(),
    )
    .unwrap();
    let finding = ctx.worktrees();
    assert_eq!(finding.cleanup.len(), 1);
    assert_eq!(finding.needs_you.len(), 1);
    assert!(finding.needs_you[0].contains("Git could not list worktrees"));
    assert!(finding.needs_you[0].contains("not a git repository"));
    assert!(!finding.message.contains("git -C"));
}

#[test]
fn git_entry_protects_a_record_even_when_it_is_a_dangling_link() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("protected");
    fs::create_dir(&path).unwrap();
    std::os::unix::fs::symlink("gone", path.join(".git")).unwrap();
    let list = format!(
        "worktree {}\0prunable\0\0worktree {}\0prunable\0\0",
        root.path().join("missing").display(),
        path.display()
    );
    let plan = assess("/clone", &list).unwrap();
    assert_eq!(plan.count, 0);
    assert!(plan.needs_you[0].contains(".git"));
}

use super::*;

#[test]
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn disconnected_drive_blocks_the_entire_clone_at_preview_and_execution() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let clone = home.join("clone");
    fs::create_dir(&clone).unwrap();
    let (missing, listing) = offline_clone(home);
    let output = doctor(home)
        .env("ORCH_INSTALL_DIR", &clone)
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&output.stdout).unwrap();
    let message = data["checks"]["Worktrees"]["message"].as_str().unwrap();
    assert!(
        message.contains(&missing) && message.contains("Connect the drive"),
        "{message}"
    );
    assert!(!message.contains("Prune "), "{message}");
    let output = prune(home, &clone, &listing);
    assert!(!output.status.success() && !home.join("pruned").exists());
    let log = String::from_utf8(output.stdout).unwrap();
    assert!(log.contains("Connect the drive"), "{log}");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn offline_clone(home: &Path) -> (String, String) {
    let drive = if cfg!(target_os = "macos") {
        "/Volumes"
    } else {
        "/mnt"
    };
    let missing = format!("{drive}/orch-test-disconnected-drive/repo");
    let listing = format!(
        "worktree {}\0prunable\0\0worktree {missing}\0prunable\0\0",
        home.join("deleted").display()
    );
    fs::write(home.join("listing"), &listing).unwrap();
    fake(
        home,
        "git",
        r#"case "$*" in
    *"worktree list"*) /bin/cat "$HOME/listing";;
    *"worktree prune"*) /usr/bin/touch "$HOME/pruned";;
    *) exit 1;;
    esac"#,
    );
    (missing, listing)
}

fn prune(home: &Path, clone: &Path, listing: &str) -> std::process::Output {
    use sha2::{Digest, Sha256};
    let state = home.join(".orch/state/open-work");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("open-work.json"),
        serde_json::json!({"clones":[clone]}).to_string(),
    )
    .unwrap();
    let fingerprint = hex::encode(Sha256::digest(listing));
    let mut plan = tempfile::tempfile().unwrap();
    serde_json::to_writer(&plan, &serde_json::json!([["prune", clone, fingerprint]])).unwrap();
    std::io::Seek::rewind(&mut plan).unwrap();
    Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", home)
        .env("ORCH_INSTALL_DIR", clone)
        .arg("doctor-batch")
        .stdin(plan)
        .output()
        .unwrap()
}

#[test]
fn git_entry_refuses_prune_without_touching_worktrees() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let clone = home.join("clone");
    let protected = home.join("protected");
    fs::create_dir(&clone).unwrap();
    fs::create_dir(&protected).unwrap();
    let git = protected.join(".git");
    std::os::unix::fs::symlink("missing", &git).unwrap();
    let listing = format!(
        "worktree {}\0prunable\0\0worktree {}\0prunable\0\0",
        home.join("gone").display(),
        protected.display()
    );
    fs::write(home.join("listing"), &listing).unwrap();
    fake(
        home,
        "git",
        r#"case "$*" in
        *"worktree list"*) /bin/cat "$HOME/listing";;
        *) /usr/bin/touch "$HOME/touched";;
    esac"#,
    );
    let output = prune(home, &clone, &listing);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("still has a .git entry")
    );
    assert!(!home.join("touched").exists());
    assert_eq!(fs::read_link(git).unwrap(), Path::new("missing"));
}

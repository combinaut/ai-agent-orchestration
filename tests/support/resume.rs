use super::{Path, command, fs, home};
use std::os::unix::fs::{MetadataExt, symlink};
use std::process::Command;

fn interrupted(home: &Path, name: &str, target: &str) {
    let old = home.join(".claude").join(name);
    let new = home.join(".orch").join(target);
    let journal = home.join(".orch/setup/journal").join(name);
    let meta = old.metadata().unwrap();
    let entry = serde_json::json!({"from":old,"to":new,"uid":meta.uid(),"gid":meta.gid(),
        "mode":meta.mode(),"device":meta.dev(),"inode":meta.ino()});
    fs::create_dir_all(journal.parent().unwrap()).unwrap();
    fs::create_dir_all(new.parent().unwrap()).unwrap();
    fs::write(journal, entry.to_string()).unwrap();
    symlink(&new, &new).unwrap();
}

fn slot_count(home: &Path, custom: Option<&Path>) -> String {
    let mut child = Command::new(home.join(".local/bin/heavy-slot"));
    child.env_clear().env("HOME", home).env(
        "PATH",
        "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
    );
    if let Some(dir) = custom {
        child.env("ORCH_HEAVY_SLOTS_DIR", dir);
    }
    let out = child.arg("count").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn setup_recovers_staged_links_and_keeps_a_held_slot() {
    let temp = home();
    let root = temp.path();
    let old = root.join(".claude");
    fs::create_dir(old.join("heavy-slots")).unwrap();
    fs::write(
        old.join("heavy-slots/worker"),
        format!("{}\n", std::process::id()),
    )
    .unwrap();
    fs::write(old.join("orchestration.toml"), "pr.author='me'").unwrap();
    fs::write(old.join(".orch-links"), "").unwrap();
    interrupted(root, "heavy-slots", "state/slots");
    interrupted(root, "orchestration.toml", "settings.toml");
    interrupted(root, ".orch-links", "setup/links");
    let result = command(root, false, "none").output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(slot_count(root, None), "1\n");
    assert_eq!(
        slot_count(root, Some(&root.join(".orch/state/slots"))),
        "1\n"
    );
    assert!(root.join(".orch/setup/journal/complete").is_file());
    guard(root);
}

#[test]
fn overrides_leave_external_settings_and_slot_records_in_place() {
    let temp = home();
    let root = temp.path();
    let file = root.join("personal.toml");
    fs::write(&file, "[statusline]\nblocks=['model']\n").unwrap();
    let slots = root.join("slots");
    fs::create_dir(&slots).unwrap();
    fs::write(slots.join("worker"), format!("{}\n", std::process::id())).unwrap();
    let result = command(root, false, "none")
        .env("ORCH_CONFIG", &file)
        .env("ORCH_HOME", root.join("kit"))
        .env("ORCH_HEAVY_SLOTS_DIR", &slots)
        .env("ORCH_REPO_PATH", root.join("custom"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(root.join("kit/setup/journal/complete").is_file());
    assert!(root.join("custom/.git").is_dir());
    assert!(file.is_file());
    assert!(!root.join("kit/settings.toml").exists());
    assert!(!root.join(".orch").exists());
    assert_eq!(slot_count(root, Some(&slots)), "1\n");
}

fn guard(root: &Path) {
    use std::io::Write;
    use std::process::Stdio;
    let payload = serde_json::json!({"tool_name":"Bash","cwd":root,"tool_input":{"command":"git push origin main"}});
    let mut child = Command::new("python3")
        .env_clear()
        .env("HOME", root)
        .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
        .arg(root.join(".claude/hooks/guard-bash.py"))
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("main"),
        "{out:?}"
    );
}

#[test]
fn plan_does_not_stage_or_write() {
    let temp = home();
    let root = temp.path();
    fs::create_dir(root.join(".claude/heavy-slots")).unwrap();
    let out = command(root, false, "none").arg("plan").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("relocate\t"));
    assert!(!root.join(".orch").exists());
    assert!(!root.join(".claude/heavy-slots").is_symlink());
}

#[test]
fn busy_slot_writer_leaves_services_unfenced() {
    let temp = home();
    let root = temp.path();
    let lock = root.join(".claude/heavy-slots/.lock");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), std::process::id().to_string()).unwrap();
    let out = command(root, false, "none").output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("pause the writer"),
        "{out:?}"
    );
    for marker in ["services", "restart"] {
        assert!(!root.join(".orch/setup/journal").join(marker).exists());
    }
}

use super::*;

#[test]
fn retry_refreshes_an_older_install_without_a_record() {
    let temp = home();
    let root = temp.path();
    let exe = root.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_orch"), &exe).unwrap();
    let curl = root.join("bin/curl");
    fs::write(
        &curl,
        format!(
            "#!/bin/sh\necho '{{\"tag_name\":\"v{}\"}}'\n",
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o755)).unwrap();
    let old = root.join(".orch/releases/1.0.0/skills/example");
    fs::create_dir_all(&old).unwrap();
    let link = root.join(".claude/skills/example");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(old, &link).unwrap();
    let manifest = root.join(".orch/setup/links");
    fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    fs::write(manifest, format!("{}\n", link.display())).unwrap();
    let mut cmd = Command::new(exe);
    let output = setup_command::configure(&mut cmd, root, "none")
        .args(["update", "apply"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("Updated"));
    assert!(!root.join(".orch/state/update.refresh").exists());
}

use super::*;
#[test]
fn preserves_existing_file_at_install_path() {
    let home = Home::new();
    let bin = home.0.path().join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    let original = b"#!/bin/sh\necho user-tool\n";
    fs::write(bin.join("orch"), original).unwrap();
    home.success("bash get.sh", false);
    assert_eq!(fs::read(bin.join("orch.previous")).unwrap(), original);
    assert!(!bin.join(".orch.previous.owner").exists());
    fs::write(home.0.path().join("release"), "#!/bin/sh\necho second").unwrap();
    home.success("bash get.sh", false);
    assert_eq!(fs::read(bin.join("orch.previous")).unwrap(), original);
    assert!(bin.join(".orch.previous.1.owner").exists());
}

#[test]
fn five_installs_rotate_only_owned_backups() {
    let home = Home::new();
    let root = home.0.path();
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("orch.previous"), "foreign").unwrap();
    let mut previous = None;
    for version in 1..=5 {
        let release = format!("#!/bin/sh\necho {version}\n");
        fs::write(root.join("release"), &release).unwrap();
        home.success("bash get.sh", false);
        if let Some(previous) = previous {
            assert_eq!(
                fs::read_to_string(bin.join("orch.previous.1")).unwrap(),
                previous
            );
        }
        assert_eq!(
            fs::read_to_string(bin.join("orch.previous")).unwrap(),
            "foreign"
        );
        assert!(!bin.join("orch.previous.2").exists());
        previous = Some(release);
    }
}

#[test]
fn changed_backup_is_preserved() {
    let home = Home::new();
    let root = home.0.path();
    let bin = root.join(".local/bin");
    fs::create_dir_all(&bin).unwrap();
    home.success("bash get.sh", false);
    fs::write(root.join("release"), "#!/bin/sh\necho second").unwrap();
    home.success("bash get.sh", false);
    fs::write(bin.join("orch.previous"), "foreign").unwrap();
    fs::write(root.join("release"), "#!/bin/sh\nexit 0").unwrap();
    home.success("bash get.sh", false);
    assert_eq!(
        fs::read_to_string(bin.join("orch.previous")).unwrap(),
        "foreign"
    );
    assert!(bin.join("orch.previous.1").exists());
}

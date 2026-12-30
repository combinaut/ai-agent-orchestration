use super::*;

fn upgraded_home() -> Home {
    let home = Home::new();
    home.success("bash get.sh", false);
    fs::write(home.0.path().join("release"), "#!/bin/sh\necho second").unwrap();
    home.success("bash get.sh", false);
    home
}

#[test]
fn local_build_survives_two_installs_with_owned_backup() {
    let home = upgraded_home();
    let root = home.0.path();
    let bin = root.join(".local/bin");
    let local = b"#!/bin/sh\necho local-build\n";
    fs::remove_file(bin.join("orch")).unwrap();
    fs::write(bin.join("orch"), local).unwrap();
    for version in ["third", "fourth"] {
        fs::write(root.join("release"), format!("#!/bin/sh\necho {version}")).unwrap();
        home.success("bash get.sh", false);
        assert_eq!(fs::read(bin.join("orch.previous.1")).unwrap(), local);
        assert!(!bin.join(".orch.previous.1.owner").exists());
        let output = home.run(".local/bin/orch", "ok", false);
        assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), version);
    }
}

#[test]
fn interrupted_install_recovers_after_swap() {
    let home = upgraded_home();
    let root = home.0.path();
    let bin = root.join(".local/bin");
    let mv = root.join("mv");
    fs::write(
        &mv,
        r#"#!/bin/sh
/bin/mv "$@" || exit 1
if [ "$3" = "$HOME/.local/bin/orch" ]; then kill -TERM "$PPID"; fi
"#,
    )
    .unwrap();
    fs::set_permissions(&mv, fs::Permissions::from_mode(0o700)).unwrap();
    let swapped = "#!/bin/sh\necho swapped";
    fs::write(root.join("release"), swapped).unwrap();
    assert!(!home.run("bash get.sh", "ok", false).status.success());
    assert_eq!(fs::read_to_string(bin.join("orch")).unwrap(), swapped);
    fs::remove_file(mv).unwrap();
    fs::write(root.join("release"), "#!/bin/sh\necho recovered").unwrap();
    home.success("bash get.sh", false);
    assert_eq!(
        fs::read_to_string(bin.join("orch.previous.1")).unwrap(),
        swapped
    );
    assert_eq!(
        home.run(".local/bin/orch", "ok", false).stdout,
        b"recovered\n"
    );
}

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

#[test]
fn installer_download_limit() {
    for (size, accepted) in [(16, true), (200, false)] {
        let home = Home::new();
        let root = home.0.path();
        let bytes = size * 1024 * 1024 + 1;
        let release = fs::OpenOptions::new()
            .write(true)
            .open(root.join("release"))
            .unwrap();
        release.set_len(bytes).unwrap();
        let out = home.run("bash get.sh --no-setup", "ok", false);
        let binary = root.join(".local/bin/orch");
        if accepted {
            assert!(out.status.success(), "{out:?}");
            assert_eq!(binary.metadata().unwrap().len(), bytes);
        } else {
            assert_eq!(out.status.code(), Some(63));
            assert!(!binary.exists());
        }
    }
}

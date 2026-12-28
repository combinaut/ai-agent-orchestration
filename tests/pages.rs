//! Checks the staged GitHub Pages artifact.
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

/// Stand-ins for the pinned mdBook and Lychee; `mdbook build` copies the staged sources.
fn fake_tools(dir: &Path) -> String {
    let mdbook = "#!/bin/sh\n\
        [ \"$1\" = --version ] && { echo 'mdbook v0.5.4'; exit 0; }\n\
        cp -R \"$2/docs\" \"$4\"\n";
    for (name, script) in [("mdbook", mdbook), ("lychee", "#!/bin/sh\n")] {
        let path = dir.join(name);
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    format!("{}:/usr/bin:/bin", dir.display())
}

fn assert_page_copied(site: &Path) {
    let assets = fs::read_dir("site/assets")
        .unwrap()
        .map(|entry| Path::new("assets").join(entry.unwrap().file_name()));
    for file in ["index.html", "style.css", "site.js"]
        .map(Into::into)
        .into_iter()
        .chain(assets)
    {
        assert_eq!(
            fs::read(site.join(&file)).unwrap(),
            fs::read(Path::new("site").join(&file)).unwrap()
        );
    }
}

#[test]
fn pages_stages_the_site_and_installers() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("_site");
    let output = Command::new("sh")
        .arg("site/build.sh")
        .arg(&site)
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", fake_tools(dir.path()))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        fs::read(site.join("install-pre")).unwrap(),
        include_bytes!("../site/install-pre.sh")
    );
    assert_eq!(
        fs::read(site.join("install")).unwrap(),
        include_bytes!("../get.sh")
    );
    assert_eq!(
        fs::read_to_string(site.join("CNAME")).unwrap(),
        "orch.combinaut.com\n"
    );
    assert_page_copied(&site);
    let summary = fs::read_to_string(site.join("docs/SUMMARY.md")).unwrap();
    assert!(summary.contains("](installer.md)"));
    let installer = fs::read_to_string(site.join("docs/installer.md")).unwrap();
    assert!(!installer.contains("](../"), "{installer}");
    assert!(!site.join("docs/assets/screens/capture.cjs").exists());
}

#[test]
fn pre_release_installer_prints_retry_hint_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new("/bin/bash")
        .arg("site/install-pre.sh")
        .env_clear()
        .env("HOME", dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        output
            .stderr
            .ends_with(b"Run the same line again to go on.\n")
    );
}

//! Checks the staged GitHub Pages artifact.
use std::{fs, process::Command};

#[test]
fn pages_serves_the_installer_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("_site");
    let output = Command::new("sh")
        .arg("site/build.sh")
        .arg(&site)
        .env_clear()
        .env("HOME", dir.path())
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read_dir(&site).unwrap().count(), 3);
    assert_eq!(
        fs::read(site.join("install")).unwrap(),
        include_bytes!("../get.sh")
    );
    assert_eq!(
        fs::read_to_string(site.join("CNAME")).unwrap(),
        "orch.combinaut.com\n"
    );
    let index = fs::read_to_string(site.join("index.html")).unwrap();
    assert!(index.contains(r#"http-equiv="refresh" content="0; url=https://github.com/combinaut/ai-agent-orchestration""#));
}

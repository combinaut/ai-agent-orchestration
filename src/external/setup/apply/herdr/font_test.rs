use super::*;
use std::{env, os::unix::fs::PermissionsExt, process::Command};

#[test]
fn failed_cache_refresh_reports_a_notice() {
    if env::var_os("ORCH_TEST_CACHE").is_none() {
        let temp = tempfile::tempdir().unwrap();
        let cache = temp.path().join("fc-cache");
        fs::write(&cache, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(cache, fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(env::current_exe().unwrap())
            .env_clear()
            .env("HOME", temp.path())
            .env("PATH", temp.path())
            .env("ORCH_TEST_CACHE", "1")
            .arg("failed_cache_refresh_reports_a_notice")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        return;
    }
    let mut f = Facts::default();
    f.layout.system = System::Linux;
    f.layout.home = env::var_os("HOME").unwrap().into();
    f.layout.repo = env!("CARGO_MANIFEST_DIR").into();
    f.settings.services = Some(false);
    let mut writer = Writer::new(&f, &[], "").unwrap();
    let path = f.layout.home.join("font.ttf");
    let result = writer.font(&path);
    assert!(path.is_file());
    result.unwrap();
    assert!(writer.notice.unwrap().contains("fc-cache"));
}

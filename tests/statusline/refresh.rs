use super::{Command, Stdio, fs};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

struct Cache {
    home: tempfile::TempDir,
    cache: PathBuf,
}

impl Cache {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(".claude/coordinator");
        fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("usage-cache.json");
        fs::write(&cache, "{}").unwrap();
        let codex = home.path().join("codex");
        fs::write(
            &codex,
            "#!/bin/sh\nprintf 'called\\n' >> \"$HOME/probes\"\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(codex, fs::Permissions::from_mode(0o700)).unwrap();
        Self { home, cache }
    }

    fn age(&self) {
        fs::File::options()
            .write(true)
            .open(&self.cache)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(360))
            .unwrap();
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
        command
            .arg("statusline")
            .env_clear()
            .env("HOME", self.home.path())
            .env("PATH", self.home.path())
            .env("ORCH_STATUSLINE_BLOCKS", "usage")
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        command
    }
}

fn wait_for_refresh(cache: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !fs::read_to_string(cache).unwrap().contains("\"limits\"") {
        assert!(
            Instant::now() < deadline,
            "refresh did not publish the cache"
        );
        std::thread::yield_now();
    }
}

#[test]
fn stale_cache_schedules_one_refresh_across_status_lines() {
    let kit = Cache::new();
    kit.age();
    let first = kit.command().spawn().unwrap();
    let second = kit.command().spawn().unwrap();
    assert!(first.wait_with_output().unwrap().status.success());
    assert!(second.wait_with_output().unwrap().status.success());
    wait_for_refresh(&kit.cache);
    let probes = kit.home.path().join("probes");
    assert_eq!(fs::read_to_string(&probes).unwrap(), "called\n");

    let attempt = kit.cache.with_extension("attempt");
    let stamp = fs::metadata(&attempt).unwrap().modified().unwrap();
    fs::remove_file(&kit.cache).unwrap();
    assert!(kit.command().status().unwrap().success());
    assert_eq!(fs::metadata(attempt).unwrap().modified().unwrap(), stamp);
    assert_eq!(fs::read_to_string(probes).unwrap(), "called\n");
}

#[test]
fn fresh_cache_skips_the_refresh() {
    let kit = Cache::new();
    let attempt = kit.cache.with_extension("attempt");
    assert!(kit.command().status().unwrap().success());
    assert!(!attempt.exists());
}

#[test]
fn held_lock_skips_the_refresh() {
    let kit = Cache::new();
    kit.age();
    let lock = fs::File::create(kit.cache.with_extension("lock")).unwrap();
    lock.try_lock().unwrap();
    assert!(kit.command().status().unwrap().success());
    assert!(!kit.cache.with_extension("attempt").exists());
    assert!(!kit.home.path().join("probes").exists());
}

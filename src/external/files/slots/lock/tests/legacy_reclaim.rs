use std::thread;

use super::*;

fn prepare_reclaim_barrier(home: &Path) {
    fs::create_dir(home).unwrap();
    let shim = |name: &str, body: &str| {
        let path = home.join(name);
        fs::write(
            &path,
            format!("#!/bin/bash\n{body}\nexec /bin/{name} \"$@\"\n"),
        )
        .unwrap();
        fs::set_permissions(path, PermissionsExt::from_mode(0o700)).unwrap();
    };
    shim(
        "cat",
        r#"if [[ $1 == */.lock/pid && ! -e $HOME/released ]]; then
    /bin/mv "$ORCH_HEAVY_SLOTS_DIR/.lock" "$HOME/released"
fi"#,
    );
    shim(
        "mkdir",
        r#"if [[ $1 == */.lock-reclaim ]]; then
    touch "$HOME/stale"
    until [[ -e $HOME/go ]]; do (( SECONDS < 10 )) || exit 1; done
fi"#,
    );
}

fn old_contender(home: &Path, slots: &Path) -> std::process::Child {
    use std::process::Command;
    Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/heavy-slot"))
        .env("HOME", home)
        .env_remove("ORCH_CONFIG")
        .env("ORCH_HEAVY_SLOTS_DIR", slots)
        .env("ORCH_HEAVY_SLOTS_MAX", "1")
        .env(
            "PATH",
            format!("{}:{}", home.display(), std::env::var("PATH").unwrap()),
        )
        .args(["take", "b-job", "--wait-max", "0", "--", "true"])
        .spawn()
        .unwrap()
}

fn finish_old_take(mut old: std::process::Child) -> std::process::ExitStatus {
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = old.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > Duration::from_secs(15) {
            let _ = old.kill();
            panic!("old take timed out");
        }
        thread::yield_now();
    }
}

#[test]
fn old_empty_owner_reclaim_cannot_displace_a_fresh_rust_lock() {
    use std::time::Instant;
    let f = Folder::new();
    f.add_lock(&std::process::id().to_string());
    let home = f.path(".home");
    prepare_reclaim_barrier(&home);
    let old = old_contender(&home, f.dir.path());
    let start = Instant::now();
    while !home.join("stale").exists() {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::yield_now();
    }
    let Ok(LockAttempt::Acquired(lock)) = f.lock_after(Duration::ZERO) else {
        panic!()
    };
    fs::write(home.join("go"), "").unwrap();
    let status = finish_old_take(old);
    assert_eq!(status.code(), Some(75));
    assert!(lock.held());
    let name = "a-job".parse().unwrap();
    f.files
        .publish(&lock, &name, ProcessId::own())
        .unwrap()
        .unwrap();
    assert_eq!(f.files.entries().unwrap().len(), 1);
}

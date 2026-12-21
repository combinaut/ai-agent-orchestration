use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use super::sandbox::{Sandbox, Tool};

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

fn old_contender(sandbox: &Sandbox, shims: &Path) -> Child {
    sandbox
        .command(Tool::Old)
        .env("ORCH_HEAVY_SLOTS_MAX", "1")
        .env(
            "PATH",
            format!("{}:{}", shims.display(), std::env::var("PATH").unwrap()),
        )
        .args(["take", "b-job", "--wait-max", "0", "--", "true"])
        .spawn()
        .unwrap()
}

fn finish_old_take(mut old: Child) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = old.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > Duration::from_secs(15) {
            old.kill().unwrap();
            old.wait().unwrap();
            panic!("old take timed out");
        }
        thread::yield_now();
    }
}

#[test]
fn old_empty_owner_reclaim_preserves_a_fresh_owner() {
    let sandbox = Sandbox::new();
    let home = sandbox.0.path();
    let lock = sandbox.slot_file(".lock");
    let fresh = sandbox.slot_file(".lock.pending");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), std::process::id().to_string()).unwrap();
    fs::write(lock.join("started"), "1\n").unwrap();
    fs::create_dir(&fresh).unwrap();
    let pid = format!("{}\n", std::process::id());
    fs::write(fresh.join("pid"), &pid).unwrap();
    fs::write(fresh.join("started"), "2\n").unwrap();

    let shims = home.join("shims");
    prepare_reclaim_barrier(&shims);
    let old = old_contender(&sandbox, &shims);
    let start = Instant::now();
    while !home.join("stale").exists() {
        assert!(start.elapsed() < Duration::from_secs(10));
        thread::yield_now();
    }
    fs::rename(fresh, &lock).unwrap();
    fs::write(home.join("go"), "").unwrap();
    assert_eq!(finish_old_take(old).code(), Some(75));
    assert_eq!(fs::read_to_string(lock.join("pid")).unwrap(), pid);
    assert_eq!(fs::read_to_string(lock.join("started")).unwrap(), "2\n");
}

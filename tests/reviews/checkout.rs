use super::*;
use std::os::unix::fs::PermissionsExt;
use std::{io::Write, process::Stdio};
fn tree(r: &Repo) -> Value {
    let out =
        r.f.command(&["sweep", "tree"])
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&r.path)
            .output()
            .unwrap();
    serde_json::from_str(&r.f.assert(out, 0)).unwrap()
}
pub(super) fn checkout() {
    let mut r = Repo::new();
    let head = std::mem::replace(&mut r.head, r.base.clone());
    assert!(
        r.f.assert(r.command().output().unwrap(), 1)
            .contains(&format!("HEAD is {head}, not {}", r.base))
    );
    r.head = head;
    let path = r.path.join("loose.txt");
    fs::write(&path, "one").unwrap();
    let first = tree(&r);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    let mode = tree(&r);
    fs::write(&path, "two").unwrap();
    let changed = tree(&r);
    assert_ne!(first["untracked"], mode["untracked"]);
    assert_ne!(mode["untracked"], changed["untracked"]);
    fs::rename(path, r.path.join("renamed.txt")).unwrap();
    let renamed = tree(&r);
    assert_eq!(
        renamed["untracked"]["renamed.txt"],
        changed["untracked"]["loose.txt"]
    );
    assert_ne!(renamed["untracked_hash"], changed["untracked_hash"]);
    isolated(&r);
    invalid_path();
}
fn isolated(r: &Repo) {
    let probe = r.f.root.path().join("probe");
    fs::write(&probe, "#!/bin/sh\necho ran > \"$HOME/marker\"\n/bin/cat\n").unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let includes = r.f.root.path().join("included");
    fs::write(
        &includes,
        format!("[core]\nfsmonitor={}\n", probe.display()),
    )
    .unwrap();
    let hooks = r.path.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    symlink(&probe, hooks.join("post-index-change")).unwrap();
    fs::write(
        r.path.join(".gitattributes"),
        "*.txt filter=test diff=test\n",
    )
    .unwrap();
    for (key, value) in [
        ("core.hooksPath", &hooks),
        ("core.fsmonitor", &probe),
        ("include.path", &includes),
        ("filter.test.clean", &probe),
        ("diff.test.textconv", &probe),
    ] {
        git(&r.path, &["config", key, value.to_str().unwrap()]);
    }
    fs::write(r.path.join("lib/latin.txt"), "dirty").unwrap();
    tree(r);
    assert!(!r.f.root.path().join("marker").exists());
}
fn invalid_path() {
    let r = Repo::new();
    let blob = git(&r.path, &["rev-parse", "HEAD:lib/latin.txt"]);
    let mut cmd = Command::new("git")
        .env_clear()
        .env("HOME", &r.path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(&r.path)
        .args(["mktree", "-z"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut entry = format!("100644 blob {blob}").into_bytes();
    entry.extend_from_slice(b"\tbad\xff.txt\0");
    cmd.stdin.take().unwrap().write_all(&entry).unwrap();
    let tree = cmd.wait_with_output().unwrap();
    assert!(tree.status.success());
    let tree = String::from_utf8(tree.stdout).unwrap();
    let head = git(
        &r.path,
        &["commit-tree", tree.trim(), "-p", "HEAD", "-m", "filename"],
    );
    let out =
        r.f.command(&["sweep", "plan", "--base", &r.base, "--head", &head])
            .current_dir(&r.path)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
    assert_eq!(
        r.f.assert(out, 1).trim(),
        "ERROR: git diff printed a path that is not UTF-8"
    );
}

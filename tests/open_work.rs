//! Discovery through a fake Herdr and a real, local Git checkout.
use serde_json::{Value, json};
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};
fn main() {
    if let Ok(path) = env::var("FAKE_WORKSPACE") {
        return herdr(&path);
    }
    if env::args().any(|a| a == "--list") {
        if !env::args().any(|a| a == "--ignored") {
            println!("main: test");
        }
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().canonicalize().unwrap();
    let root = home.join("source");
    let sub = root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    git(&root, &["init", "-b", "fix"]);
    git(
        &root,
        &["remote", "add", "origin", "git@github.com:Person/App.git"],
    );
    git(
        &root,
        &[
            "remote",
            "add",
            "upstream",
            "https://github.com/Org/App.git",
        ],
    );
    live(&home, &root);
    fallback(&home, &root);
    migrated(&home);
}
fn migrated(home: &Path) {
    let old = home.join(".claude/coordinator/open-work.json");
    let dest = home.join(".orch/state/open-work/open-work.json");
    std::os::unix::fs::symlink(&dest, &old).unwrap();
    checked(command(home).arg("repos").output().unwrap());
    assert!(old.is_symlink() && dest.is_file());
}
fn herdr(path: &str) {
    let data = match env::args().nth(1).as_deref() {
        Some("workspace") => {
            json!({"workspaces":[{"workspace_id":"a","label":"Design"},{"workspace_id":"b","tokens":{"owner":"a"}}]})
        }
        Some("pane") => {
            json!({"panes":[{"workspace_id":"b","pane_id":"b:p1","cwd":path},{"workspace_id":"b","cwd":"/gone"}]})
        }
        Some("agent") => {
            json!({"agents":[{"name":"Architect::Design","workspace_id":"a","terminal_title_stripped":"Design"}]})
        }
        _ => panic!("unexpected call"),
    };
    println!("{}", json!({"result":data}));
}
fn git(path: &Path, args: &[&str]) {
    let status = Command::new("git")
        .env_clear()
        .env("HOME", path)
        .env("PATH", env::var_os("PATH").unwrap())
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(status.status.success(), "{status:?}");
}
fn command(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_orch"));
    c.env_clear()
        .env("HOME", home)
        .env("PATH", env::var_os("PATH").unwrap())
        .env("HERDR_BIN_PATH", env::current_exe().unwrap())
        .env("FAKE_WORKSPACE", home.join("source/sub"))
        .arg("open-work");
    c
}
fn checked(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn live(home: &Path, root: &Path) {
    let run = |name: &str| checked(command(home).arg(name).output().unwrap());
    assert_eq!(run("clones"), format!("{}\n", root.display()));
    assert_eq!(run("repos"), "Org/App\nPerson/App\n");
    assert_eq!(run("branches"), "{\"person/app:fix\":\"Design\"}\n");
    let data: Value = serde_json::from_str(&run("workspaces")).unwrap();
    assert_eq!(data["workspaces"][1]["checkout"], root.to_str().unwrap());
    assert_eq!(data["panes"][0]["pane"], "b:p1");
    let dir = home.join(".claude/coordinator/status");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("Design.md"),
        "## Open PRs\nhttps://github.com/Person/App/pull/7",
    )
    .unwrap();
    assert_eq!(run("owners"), "{\"person/app#7\":\"a\"}\n");
    fs::rename(dir.join("Design.md"), dir.join("workspace-a.md")).unwrap();
    assert_eq!(run("owners"), "{\"person/app#7\":\"a\"}\n");
}
fn fallback(home: &Path, root: &Path) {
    let path = home.join(".claude/coordinator/open-work.json");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let bytes = fs::read(&path).unwrap();
    let saved: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        saved,
        json!({"clones":[root],"repos":["Org/App","Person/App"]})
    );
    let run = || {
        command(home)
            .env("ORCH_ENV", "none")
            .arg("repos")
            .output()
            .unwrap()
    };
    let out = run();
    assert!(String::from_utf8_lossy(&out.stderr).contains("using the repos last discovered"));
    assert_eq!(checked(out), "Org/App\nPerson/App\n");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::remove_file(&path).unwrap();
    assert_eq!(run().status.code(), Some(1));
    assert!(!path.exists());
}

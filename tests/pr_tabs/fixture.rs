use serde_json::{Value, json};
use std::{env, fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

pub(super) const CONFIG: &str = include_str!("../fixtures/pr_tabs/config.toml");

pub(super) fn setup(root: &Path) {
    for (name, branch, origin) in [
        ("web", "feature", "git@github.com:Acme/WebApp.git"),
        ("other", "main", "https://github.com/acme/webapp"),
        ("plus", "feature+fix@2", "https://github.com/acme/webapp"),
    ] {
        let checkout = root.join(name);
        git(
            root,
            &["init", "-q", "-b", branch, checkout.to_str().unwrap()],
        );
        git(&checkout, &["remote", "add", "origin", origin]);
    }
    fs::create_dir(root.join("plus/sub")).unwrap();
    create_topology(root);
    executable(&root.join("gh"), include_str!("../fixtures/pr_tabs/gh.sh"));
    executable(
        &root.join("herdr"),
        include_str!("../fixtures/pr_tabs/herdr.sh"),
    );
    fs::write(root.join("config.toml"), CONFIG).unwrap();
    let coord = root.join(".claude/coordinator");
    fs::create_dir_all(coord.join("status")).unwrap();
    fs::write(
        coord.join("status/Design.md"),
        concat!(
            "## Open PRs\nhttps://github.com/Acme/WebApp/pull/7\n",
            "## Other\nhttps://github.com/Acme/WebApp/pull/8\n",
        ),
    )
    .unwrap();
    fs::create_dir_all(coord.join("worker-signals")).unwrap();
}

fn create_topology(root: &Path) {
    let tree = |name| json!({"checkout_path":root.join(name),"repo_root":root.join(name)});
    let workspaces = json!([
        {"workspace_id":"wOther","worktree":tree("other")},
        {"workspace_id":"wArch","label":"Design","worktree":tree("web")},
        {"workspace_id":"wWork","tokens":{"owner":"wArch"},"worktree":tree("web")},
        {"workspace_id":"wP"},
    ]);
    let mut panes = vec![
        json!({"workspace_id":"wOther","pane_id":"wOther:p1"}),
        json!({"workspace_id":"wArch","pane_id":"wArch:p0","agent":"claude"}),
        json!({"workspace_id":"wArch","pane_id":"wArch:p1","agent":"claude","agent_status":"idle","tokens":{"role":"architect"}}),
        json!({"workspace_id":"wWork","pane_id":"wWork:p1"}),
        json!({"workspace_id":"wWork","pane_id":"wWork:p2","agent":"claude","agent_status":"working"}),
        json!({"workspace_id":"wP","pane_id":"wP:p1","cwd":root.join("plus/sub"),"agent":"claude","agent_status":"blocked"}),
    ];
    let agents = json!([{"workspace_id":"wArch","name":"Architect::Design","terminal_title_stripped":"Design"}]);
    result(root, "workspaces", "workspaces", &workspaces);
    result(root, "agents", "agents", &agents);
    result(root, "panes", "panes", &json!(panes));
    panes.remove(2);
    result(root, "no_architect", "panes", &json!(panes));
}

fn result(root: &Path, file: &str, key: &str, rows: &Value) {
    fs::write(
        root.join(format!("{file}.json")),
        json!({"result":{key:rows}}).to_string(),
    )
    .unwrap();
}

fn git(path: &Path, args: &[&str]) {
    let output = Command::new("git")
        .env_clear()
        .env("HOME", path)
        .env("PATH", env::var_os("PATH").unwrap())
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

pub(super) fn executable(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

pub(super) fn orch(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_orch"));
    command
        .env_clear()
        .env("HOME", root)
        .env(
            "PATH",
            env::join_paths([root, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
        )
        .env("ORCH_CONFIG", root.join("config.toml"));
    command
}

use super::{Value, fs, sandbox};

pub(super) fn run() {
    poll_refuses_writes();
    poll_accepts_reads();
    poll_query_file();
    poll();
    corrupt();
}

fn poll_refuses_writes() {
    for args in [
        &["pr", "merge", "5"][..],
        &["api", "-X", "DELETE", "repos/a/b"],
        &["api", "repos/a/b", "-f", "title=test"],
        &["alias", "set", "x", "list"],
        &[
            "api",
            "graphql",
            "-f",
            "query=query { viewer { login } } mutation { test }",
        ],
        &["api", "graphql", "-F", "query=@file"],
        &["api", "--input", "data", "repos/a/b"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = sandbox(root.path())
            .arg("poll")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("orch github write"));
        assert!(!root.path().join("github.json").exists());
    }
}
fn poll_accepts_reads() {
    for args in [
        &["pr", "view", "5"][..],
        &["run", "list"],
        &["run", "list", "-w", "ci.yml"],
        &["cache", "list"],
        &["org", "list"],
        &["--version"],
        &[
            "api",
            "graphql",
            "-f",
            "query=# mutation\nquery { search(query:\"mutation\") { x } }",
        ],
        &["api", "repos/a/b"],
        &["api", "-XGET", "repos/a/b", "-f", "page=1"],
        &["api", "graphql", "-f", "query=query { viewer { login } }"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let out = sandbox(root.path())
            .env("FAKE_GH", "echo")
            .arg("poll")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(23), "{args:?}: {out:?}");
    }
}
fn poll_query_file() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("query.graphql");
    let query = "query { viewer { login } }";
    fs::write(&file, query).unwrap();
    let field = format!("query=@{}", file.display());
    let out = sandbox(root.path())
        .env("FAKE_GH", "echo")
        .args(["poll", "api", "graphql", "-F", &field])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(23));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("api|graphql|--raw-field|query={query}\n")
    );
    fs::remove_file(root.path().join("gh")).unwrap();
    fs::write(&file, "query { x } # note\nmutation { y }").unwrap();
    let out = sandbox(root.path())
        .args(["poll", "api", "graphql", "-F", &field])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

fn poll() {
    let root = tempfile::tempdir().unwrap();
    let mut cmd = sandbox(root.path());
    let result = cmd.args(["poll", "api", "two words"]).output().unwrap();
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert_eq!(result.stderr, b"gh: rate limit exceeded\n");
    assert_eq!(result.stdout, b"api|two words\n");
    let data: Value =
        serde_json::from_slice(&fs::read(root.path().join("github.json")).unwrap()).unwrap();
    assert_eq!(data["callers"]["github_poll.py"]["limited"], 1);
    assert_eq!(data["pending_start"], false);
    let skipped = cmd.output().unwrap();
    assert_eq!(skipped.stdout, b"");
    assert!(String::from_utf8_lossy(&skipped.stderr).contains("cooldown"));
}
fn corrupt() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("github.json"), "[").unwrap();
    let result = sandbox(root.path())
        .args(["poll", "api", "user"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("cooldown 60s"));
}

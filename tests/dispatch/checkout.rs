use super::*;
#[test]
fn upstream() {
    for cached in [true, false] {
        let f = Case::new();
        f.put("remote", "upstream");
        if !cached {
            f.put("missing", "");
        }
        let out = run(f.dispatch().env("STATE", "CHANGES_REQUESTED"), true);
        let log = f.read("log");
        assert!(log.contains("fetch -q -- upstream main"), "{log} {out}");
        assert_eq!(log.contains("fetch -q upstream pull/1/head"), !cached);
        assert_eq!(
            log.contains("fetch -q -- https://github.com/alex/.app.git refs/heads/feature"),
            !cached
        );
        assert!(log.contains("show upstream/main:.orchestration.toml"));
        assert!(f.read("prompt").contains("git show upstream/<base branch>"));
    }
}
#[test]
fn unavailable_head() {
    for (raw, label, fetch) in [
        ("alex\tapp\tbranch", "alex/app:branch", true),
        ("alex\tapp\t--all", "alex/app:--all", false),
        ("alex\t..\tbranch", "alex/..:branch", false),
        ("-\t-\tbranch", "-/-:branch", false),
    ] {
        let f = Case::new();
        f.put("missing", "");
        f.put("fail-fork", "");
        f.put("fork", raw);
        let out = run(&mut f.dispatch(), false);
        assert!(
            out.contains("HEAD FAILED") && out.contains(label) && out.contains("RELEASED"),
            "{out}"
        );
        assert_eq!(f.read("log").contains("fetch -q -- https:"), fetch);
        assert!(f.state().is_null());
    }
}
#[test]
fn unavailable_base() {
    for key in ["fail-base", "BAD_BASE", "cached", "missing"] {
        let f = Case::new();
        let remote = matches!(key, "fail-base" | "BAD_BASE");
        if !remote {
            f.put("remote", "none");
        }
        f.put(key, "");
        let out = run(
            f.dispatch()
                .env("BAD_BASE", if key == "BAD_BASE" { "1" } else { "" }),
            false,
        );
        assert!(
            out.contains("BASE FAILED") && out.contains("RELEASED"),
            "{out}"
        );
        assert!(f.state().is_null());
        let log = f.read("log");
        assert_eq!(log.contains("fetch -q"), key == "fail-base");
        assert!(!log.contains("worktree add") && !log.contains("mux "));
    }
}
#[test]
fn clone_order() {
    for folder in [".claude/coordinator", ".orch/state/open-work"] {
        check_clone_order(folder);
    }
}
fn check_clone_order(folder: &str) {
    let f = Case::new();
    let root = f.path("").canonicalize().unwrap();
    let fork = root.join("clone");
    let sub = root.join("sub");
    clones(&f, &root, &fork, &sub, folder);
    for expected in [&root, &fork] {
        let out = run(
            f.cmd()
                .args(["dispatch-queue", "--all"])
                .current_dir(&sub)
                .env("ORCH_CODEX_WORKER_MODEL", "")
                .env("ORCH_CODEX_SMART_MODEL", "smart"),
            true,
        );
        let data: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(data["queue"][0]["cwd"], json!(expected), "{out}");
        assert_eq!(data["model"], "smart");
        f.put("remote", "none");
    }
    let out = run(
        f.cmd()
            .args(["remote", "--repo", "acme/app", "--cwd", "clone"]),
        true,
    );
    assert_eq!(out.trim(), "upstream");
}

fn clones(
    f: &Case,
    root: &std::path::Path,
    fork: &std::path::Path,
    sub: &std::path::Path,
    folder: &str,
) {
    for path in [
        root.join(".git"),
        fork.join(".git"),
        sub.to_owned(),
        root.join(folder),
    ] {
        fs::create_dir_all(path).unwrap();
    }
    f.put("clone/remote", "upstream");
    f.put(
        &format!("{folder}/open-work.json"),
        &json!({"clones":[fork]}).to_string(),
    );
    f.put("search",&json!([{"url":URL,"number":1,"headRefOid":HEAD,"repository":{"nameWithOwner":"acme/app"}}]).to_string());
}

#[test]
fn existing_path_has_cleanup_instructions() {
    let f = Case::new();
    fs::create_dir_all(f.path(".cache/review-prs/worktrees/rev1")).unwrap();
    let out = run(&mut f.dispatch(), false);
    assert!(out.contains("git worktree remove"), "{out}");
}
#[test]
fn dirty_worktree_is_left_open_after_review() {
    let f = Case::new();
    f.proof(false);
    f.put("dirty", "");
    let out = run(&mut f.dispatch(), true);
    assert!(
        out.contains("LEFT OPEN") && out.contains("worktrees/rev1"),
        "{out}"
    );
}

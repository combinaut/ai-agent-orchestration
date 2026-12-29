use super::*;
pub(super) fn preflight(r: &Repo) {
    let reject = |args: &[&str], reason: &str| {
        let text = r.f.assert(r.command().args(args).output().unwrap(), 1);
        assert!(text.contains(reason), "{text}");
        assert!(!r.f.calls().contains("agent get"));
    };
    reject(&["--concurrency", "9"], "at most 8");
    for arg in ["0", "51", "2.5"] {
        reject(&["--max-slices", arg], "--max-slices");
    }
    reject(&["--record", "inside"], "inside the checkout");
    reject_cache_export(r, reject);
    fs::write(r.path.join("untracked"), "dirty").unwrap();
    reject(&[], "not clean");
    fs::remove_file(r.path.join("untracked")).unwrap();
    let text =
        r.f.assert(r.command().env_remove("HERDR_PANE_ID").output().unwrap(), 1);
    assert!(text.contains("worker session unavailable"));
    let text = r.f.assert(
        r.command()
            .env("ORCH_HERDR_SESSION_TIMEOUT_S", "0")
            .arg("--no-transcripts")
            .output()
            .unwrap(),
        1,
    );
    assert!(text.contains("positive integer"));
}
fn reject_cache_export(r: &Repo, reject: impl Fn(&[&str], &str)) {
    let other =
        r.f.root
            .path()
            .join(".cache/review-prs/sweeps/acme/app/2")
            .join(format!("{}.json", "a".repeat(64)));
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, "other record").unwrap();
    reject(
        &["--record", other.to_str().unwrap()],
        "outside the sweep cache",
    );
    assert_eq!(fs::read_to_string(other).unwrap(), "other record");
}
pub(super) fn failures() {
    for (role, path) in [
        ("sweep-comments", "lib/latin.txt"),
        ("pr-text", "added"),
        ("validator", "lib/latin.txt"),
    ] {
        let r = Repo::new();
        let text = r.f.assert(
            r.command()
                .env("CHANGE", role)
                .env("DEST", path)
                .output()
                .unwrap(),
            2,
        );
        assert!(text.contains("tree changed"));
        assert!(!r.record().exists() && !r.f.root.path().join("post").exists());
    }
}

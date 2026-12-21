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

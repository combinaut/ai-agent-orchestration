use super::{URL, fixture::Fixture, fs, json};
pub(super) fn run() {
    std::thread::scope(|scope| {
        for endpoint in ["/git/trees/", "/git/blobs/", "/compare/"] {
            scope.spawn(move || stalled(endpoint));
        }
    });
}
fn stalled(endpoint: &str) {
    let mut f = Fixture::new();
    f.data["stall"] = json!(endpoint);
    f.data["write"] = json!(true);
    let state = f.root.path().join("state");
    let mut cmd = f.command(&["github", "write", "--timeout", "2.5", "pr", "ready", URL]);
    cmd.env("GITHUB_POLL_STATE_DIR", &state);
    let start = std::time::Instant::now();
    let output = f.assert(cmd.output().unwrap(), 1);
    assert!(start.elapsed().as_secs() < 5);
    assert!(
        output.contains("deadline") && output.contains(endpoint),
        "{output}"
    );
    assert!(f.calls().contains(endpoint) && !f.calls().contains("pr ready"));
    fs::File::open(state.join("github-write.lock"))
        .unwrap()
        .try_lock()
        .unwrap();
    assert!(!state.join("github-write-holder.json").exists());
}

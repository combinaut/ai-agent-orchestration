use super::{Session, env, fs, install, interrupt, run_isolated, setup_fixture};
use crate::domain::setup::Action;
use crate::external::setup::git;
use std::path::Path;

fn commit(dir: &Path, args: &[&str]) -> String {
    let mut opts = vec![
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.invalid",
    ];
    opts.extend(args);
    git(dir, &opts).unwrap().trim().into()
}

#[test]
fn update_preserves_worktree_commits() {
    if env::var_os("ORCH_TEST_UPDATE").is_none() {
        return run_isolated("update_preserves_worktree_commits", "ORCH_TEST_UPDATE", "1");
    }
    let root = env::current_dir().unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let first = Session::open(false, Some("herdr".into())).unwrap();
    install(&first);
    let repo = &first.facts.layout.repo;
    let (old, new, side) = prepare(&root, repo);
    let session = Session::open(false, Some("herdr".into())).unwrap();
    let index = super::plan(&session.facts)
        .iter()
        .position(|a| matches!(a, Action::Update(_)))
        .unwrap();
    interrupt(&session, index);
    assert_eq!(commit(repo, &["rev-parse", "HEAD"]), old);
    let session = Session::open(false, Some("herdr".into())).unwrap();
    commit(&side, &["commit", "--allow-empty", "-m", "mine"]);
    let mine = commit(&side, &["rev-parse", "HEAD"]);
    install(&session);
    drop(session);
    assert_eq!(commit(repo, &["rev-parse", "HEAD"]), new);
    assert_eq!(commit(&side, &["rev-parse", "HEAD"]), mine);
}

fn prepare(root: &Path, repo: &Path) -> (String, String, std::path::PathBuf) {
    let origin = setup_fixture::origin(root);
    let old = commit(repo, &["rev-parse", "HEAD"]);
    let new = commit(
        &origin,
        &["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "update"],
    );
    commit(&origin, &["update-ref", "refs/heads/main", &new]);
    let side = root.join("side");
    commit(
        repo,
        &["worktree", "add", "-b", "side", side.to_str().unwrap()],
    );
    (old, new, side)
}

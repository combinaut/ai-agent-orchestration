use super::{Command, Home, Path, fs};

fn init_repo(repo: &Path) {
    assert!(
        Command::new("git")
            .env_clear()
            .env("HOME", repo)
            .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
            .args(["init", "-q", "-b", "main"])
            .arg(repo)
            .status()
            .unwrap()
            .success()
    );
}

pub(super) fn repositories(home: &mut Home, repo: &Path) {
    init_repo(repo);
    fs::create_dir(repo.join("app")).unwrap();
    home.check(repo, "git push");
    home.check(repo, "git grep needle");
    let config = repo.join(".orchestration.toml");
    fs::write(&config, "[guard]\nbig_repo = true\n").unwrap();
    home.check(repo, "git grep needle");
    home.check(&repo.join("app"), "git grep needle");
    home.big_repo = Some("0");
    home.check(repo, "git grep needle");
    home.big_repo = None;
    let local = repo.join(".orchestration.local.toml");
    fs::write(&local, "[guard]\nbig_repo = false\n").unwrap();
    home.check(repo, "git grep needle");
    fs::remove_file(local).unwrap();
    for broken in [
        &b"[guard\n"[..],
        b"[guard]\nbig_repo = \"yes\"\n",
        b"[heavy_slots]\nmax = 2\n",
        b"[guard]\nbig_repo = true\n# \xff\n",
        b"[guard]\nunknown = true\n",
    ] {
        fs::write(&config, broken).unwrap();
        broken_settings(home, repo);
    }
}

fn broken_settings(home: &Home, repo: &Path) {
    for command in [
        "git grep needle",
        "git cat-file --batch-all-objects --batch",
        "git ls-tree -r HEAD | git cat-file --batch",
        "git cat-file -p HEAD",
        "git status",
    ] {
        home.check(repo, command);
    }
}

#[test]
fn nested_upstream_branch() {
    let home = Home::new();
    let repo = &home.root;
    git(repo, &["init", "-q", "-b", "feature/main"]);
    git(repo, &["remote", "add", "origin", "."]);
    git(repo, &["config", "branch.feature/main.remote", "origin"]);
    git(
        repo,
        &[
            "config",
            "branch.feature/main.merge",
            "refs/heads/feature/main",
        ],
    );
    let tree = git(repo, &["mktree"]);
    let id = git(repo, &["commit-tree", &tree, "-m", "fixture"]);
    git(repo, &["update-ref", "HEAD", &id]);
    git(
        repo,
        &["update-ref", "refs/remotes/origin/feature/main", &id],
    );
    assert!(super::guard(&home, repo, "git push").success());
    check_switches(&home, repo);
    git(
        repo,
        &["config", "branch.feature/main.merge", "refs/heads/main"],
    );
    super::approved_denial(&super::guard(&home, repo, "git push"));
    git(repo, &["switch", "-c", "other"]);
    super::approved_denial(&super::guard(
        &home,
        repo,
        "git switch feature/main; git push",
    ));
}

fn check_switches(home: &Home, repo: &Path) {
    git(repo, &["branch", "main"]);
    for cmd in ["git checkout main && git push", "git switch main; git push"] {
        super::approved_denial(&super::guard(home, repo, cmd));
    }
    git(repo, &["switch", "main"]);
    assert!(super::guard(home, repo, "git checkout feature/main && git push").success());
    super::approved_denial(&super::guard(
        home,
        repo,
        "git checkout feature/main; git push",
    ));
    git(repo, &["switch", "feature/main"]);
}

fn git(repo: &Path, args: &[&str]) -> String {
    let result = Command::new("git")
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", repo)
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(result.status.success(), "{args:?}");
    String::from_utf8(result.stdout).unwrap().trim().into()
}

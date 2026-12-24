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

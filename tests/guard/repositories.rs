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
    git(
        repo,
        &["config", "branch.feature/main.merge", "refs/heads/main"],
    );
    super::approved_denial(&super::guard(&home, repo, "git push"));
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

fn branches(repo: &Path) {
    init_repo(repo);
    init_repo(&repo.join("other"));
    let tree = git(repo, &["mktree"]);
    let id = git(repo, &["commit-tree", &tree, "-m", "fixture"]);
    git(repo, &["update-ref", "refs/heads/feat/cart", &id]);
    git(repo, &["config", "branch.tracked.merge", "refs/heads/main"]);
    git(repo, &["config", "branch.main.merge", "refs/heads/main"]);
}

#[test]
fn push_after_branch_selection() {
    let home = Home::new();
    let repo = &home.root;
    branches(repo);
    for command in [
        "git switch -c fix/q && git push -u origin HEAD",
        "git switch feat/cart && git push",
        "git checkout feat/cart && git push",
        "git checkout -b fix/q && git push origin @",
    ] {
        check_hooks(&home, command, true);
    }
    for command in [
        "git switch main && git push",
        "git checkout master && git push origin HEAD",
        "git switch tracked && git push",
        "git switch feat/cart && git push origin HEAD:main",
        "git switch feat/cart || git push",
        "git switch feat/cart ; git push",
        "git switch feat/cart | git push",
        "true || git switch feat/cart && git push",
        "true | git switch feat/cart && git push",
        "! git switch feat/cart && git push",
        "git checkout file.txt && git push",
        "git switch $branch && git push",
        "git -C other switch feat/cart && git push",
        "git switch feat/cart && git -C other push",
    ] {
        check_hooks(&home, command, false);
    }
}

#[test]
fn uncertain_switch_keeps_a_possible_protected_destination() {
    let home = Home::new();
    let repo = &home.root;
    branches(repo);
    git(repo, &["symbolic-ref", "HEAD", "refs/heads/feat/cart"]);
    check_hooks(
        &home,
        "git switch main && git switch feat/cart && git push",
        true,
    );
    check_hooks(
        &home,
        "git switch main; git switch feat/cart; git push",
        false,
    );
    check_hooks(&home, "git switch -c main && git push", false);
    check_hooks(&home, "git switch main && git push", false);
    check_hooks(&home, "git checkout master && git push origin HEAD", false);
}

fn check_hooks(home: &Home, command: &str, allow: bool) {
    use super::{Exec, Value, json};
    let hook = || Exec::cmd(env!("CARGO_BIN_EXE_orch")).arg("guard");
    let data = json!({"cwd":home.root,"tool_input":{"command":command}});
    for flags in [vec![], vec!["--codex"]] {
        let result = home.invoke(hook().args(flags), &data.to_string());
        assert_eq!(
            result.exit_status.code(),
            Some(if allow { 0 } else { 2 }),
            "{command}"
        );
    }
    let event =
        json!({"cwd":home.root,"toolCall":{"name":"run_command","args":{"CommandLine":command}}});
    let result = home.invoke(hook().arg("--agy"), &event.to_string());
    let reply: Value = serde_json::from_str(&result.stdout_str()).unwrap();
    assert_eq!(
        reply["decision"],
        if allow { "auto_approve" } else { "deny" },
        "{command}"
    );
}

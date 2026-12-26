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
    git(repo, &["update-ref", "refs/heads/main", &id]);
    git(repo, &["config", "branch.tracked.merge", "refs/heads/main"]);
    git(repo, &["config", "branch.main.merge", "refs/heads/main"]);
}

#[path = "daily.rs"]
mod daily;
#[path = "switches.rs"]
mod switches;

#[test]
fn push_after_branch_selection() {
    let home = Home::new();
    let repo = &home.root;
    branches(repo);
    fs::create_dir(repo.join("app")).unwrap();
    fs::write(repo.join("file.txt"), "").unwrap();
    git(repo, &["config", "branch.autoSetupMerge", "inherit"]);
    git(repo, &["config", "push.default", "upstream"]);
    check_table(&home, switches::SWITCHES);
}

#[test]
fn daily_pushes() {
    let home = Home::new();
    let repo = &home.root;
    branches(repo);
    git(repo, &["remote", "add", "origin", "."]);
    for name in ["feat/remote", "main", "master"] {
        git(
            repo,
            &["update-ref", &format!("refs/remotes/origin/{name}"), "HEAD"],
        );
    }
    fs::create_dir(repo.join("src")).unwrap();
    for file in ["package-lock.json", "src/a.rs", "c", "main", "master"] {
        fs::write(repo.join(file), "").unwrap();
    }
    git(repo, &["add", "c"]);
    fs::remove_file(repo.join("c")).unwrap();
    check_table(&home, daily::DAILY);
    check_table(
        &home,
        &[
            ("git checkout c && git push", "feat/cart", true),
            ("git checkout c && git push", "main", false),
            ("git checkout '*.rs' && git push", "main", false),
            ("git checkout missing && git push", "main", true),
            ("git checkout -f '*.rs' && git push", "feat/cart", true),
            (
                "git checkout -b fix/z -t origin/main && git push origin HEAD",
                "main",
                true,
            ),
            ("git -C src checkout main && git push", "feat/cart", false),
            ("git checkout main && git -C src push", "feat/cart", false),
        ],
    );
}

fn check_table(home: &Home, cases: &[(&str, &str, bool)]) {
    let repo = &home.root;
    let mut failures = vec![];
    for &(command, branch, allow) in cases {
        git(
            repo,
            &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")],
        );
        if !check_hooks(home, command, allow) {
            failures.push((command, branch, allow));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

fn check_hooks(home: &Home, command: &str, allow: bool) -> bool {
    use super::{Exec, Value, json};
    let hook = || Exec::cmd(env!("CARGO_BIN_EXE_orch")).arg("guard");
    let data = json!({"cwd":home.root,"tool_input":{"command":command}});
    let mut ok = true;
    for flags in [vec![], vec!["--codex"]] {
        let result = home.invoke(hook().args(flags), &data.to_string());
        ok &= result.exit_status.code() == Some(if allow { 0 } else { 2 });
    }
    let event =
        json!({"cwd":home.root,"toolCall":{"name":"run_command","args":{"CommandLine":command}}});
    let result = home.invoke(hook().arg("--agy"), &event.to_string());
    let reply: Value = serde_json::from_str(&result.stdout_str()).unwrap();
    ok && reply["decision"] == if allow { "auto_approve" } else { "deny" }
}

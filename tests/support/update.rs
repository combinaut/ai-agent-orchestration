use super::{Command, Path, fs, home, install};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .env_clear()
        .env("HOME", dir)
        .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn fast_forward_installs_new_skill_and_protects_dirty_files() {
    let temp = home();
    let root = temp.path();
    install(root, false);
    let repo = root.join(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    advance(root, &repo);
    git(&repo, &["fetch", "origin"]);
    let preview = super::plan::preview(root, "none", &["--links-only"], 0);
    assert!(
        preview.contains("update\t")
            && preview.contains("skills/test-update")
            && preview.contains("remove\t")
            && preview.contains("orch.coord-watcher-host.service.template"),
        "{preview}"
    );
    assert!(!preview.contains("register\t"));
    let update = super::command(root, false, "none")
        .env("ORCH_REPO_URL", root.join("fixture"))
        .arg("--links-only")
        .output()
        .unwrap();
    assert!(update.status.success(), "{update:?}");
    let skill = repo.join("skills/test-update/SKILL.md");
    assert_eq!(
        fs::read_to_string(root.join(".agents/skills/test-update/SKILL.md")).unwrap(),
        "test"
    );
    assert!(
        !root
            .join(".claude/coordinator/watchers/service/linux/orch.coord-watcher-host.service.template")
            .is_symlink()
    );
    assert_eq!(super::plan::preview(root, "none", &["--links-only"], 0), "");
    dirty(root, &skill);
}
fn dirty(root: &Path, skill: &Path) {
    fs::write(skill, "mine").unwrap();
    super::plan::preview(root, "none", &[], 1);
    let result = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", root)
        .env(
            "PATH",
            format!(
                "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin",
                root.display()
            ),
        )
        .env("ORCH_ENV", "none")
        .arg("setup")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("local changes"));
    assert_eq!(fs::read_to_string(skill).unwrap(), "mine");
}

fn advance(root: &Path, repo: &Path) {
    git(
        root,
        &[
            "clone",
            "-q",
            super::setup_fixture::origin(root).to_str().unwrap(),
            "fixture",
        ],
    );
    let fixture = root.join("fixture");
    for checkout in [repo, fixture.as_path()] {
        git(checkout, &["config", "maintenance.auto", "false"]);
    }
    git(&fixture, &["switch", "-c", "fixture-upstream"]);
    git(
        repo,
        &["remote", "set-url", "origin", fixture.to_str().unwrap()],
    );
    git(repo, &["fetch", "origin"]);
    git(
        repo,
        &[
            "switch",
            "-c",
            "fixture-local",
            "--track",
            "origin/fixture-upstream",
        ],
    );
    add_skill(&fixture);
}
fn add_skill(fixture: &Path) {
    fs::create_dir(fixture.join("skills/test-update")).unwrap();
    fs::write(fixture.join("skills/test-update/SKILL.md"), "test").unwrap();
    git(fixture, &["add", "skills/test-update"]);
    git(
        fixture,
        &[
            "rm",
            "-q",
            "coordinator/watchers/service/linux/orch.coord-watcher-host.service.template",
        ],
    );
    git(
        fixture,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-m",
            "test: add fixture skill",
        ],
    );
}

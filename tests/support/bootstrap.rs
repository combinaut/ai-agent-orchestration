use super::*;
use std::{os::unix::fs::MetadataExt, process::Output};

fn start(root: &Path) -> Command {
    command(root, "none")
}

fn succeeds(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    super::setup_command::cli_stdout(&stdout).to_owned()
}

fn rejects(out: &Output, msg: &str) {
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(msg),
        "{out:?}"
    );
}

#[test]
fn destination_is_read_only() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    let mut cmd = start(&root);
    cmd.arg("--print-repo-path");
    let default = root.join(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    assert_eq!(Path::new(succeeds(&mut cmd).trim()), default);
    fs::write(
        root.join(".claude/orchestration.toml"),
        "install.repo_path='~/custom clone'",
    )
    .unwrap();
    assert_eq!(
        Path::new(succeeds(&mut cmd).trim()),
        root.join("custom clone")
    );
    cmd.env("ORCH_REPO_PATH", "~/override");
    assert_eq!(Path::new(succeeds(&mut cmd).trim()), root.join("override"));
    cmd.env("ORCH_INSTALL_DIR", "~/selected");
    assert_eq!(Path::new(succeeds(&mut cmd).trim()), root.join("selected"));
    let old = root.join(".claude/ai-agent-orchestration");
    fs::create_dir_all(old.join("hooks")).unwrap();
    fs::write(old.join("hooks/guard-bash.py"), "old").unwrap();
    cmd.env("ORCH_INSTALL_DIR", &old);
    assert_eq!(Path::new(succeeds(&mut cmd).trim()), default);
    assert!(!root.join(".orch").exists());
    assert!(!root.join(".claude/.orch-links").exists());
}

#[test]
fn clone_reused_by_config_and_install_dir() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    let repo = root.join("clone with spaces");
    let first = succeeds(start(&root).env("ORCH_INSTALL_DIR", "~/clone with spaces"));
    assert!(first.contains("cloned") && first.contains("Done:"));
    let before = repo.metadata().unwrap().ino();
    let config = root.join(".orch/settings.toml");
    fs::write(
        &config,
        "install.repo_path='~/clone with spaces'\ninstall.env='none'\nstatusline.blocks=[]\n",
    )
    .unwrap();
    let link = root.join(".local/bin/orch-settings");
    fs::remove_file(&link).unwrap();
    let original = fs::read(&config).unwrap();
    let text = succeeds(start(&root).env_remove("ORCH_ENV"));
    assert_eq!(fs::read(&config).unwrap(), original);
    assert!(!text.contains("]: "));
    assert!(text.contains("Setup installs watcher services by default"));
    assert!(text.contains("up to date") && text.contains("env step"));
    assert_eq!(repo.metadata().unwrap().ino(), before);
    assert_eq!(
        fs::read_link(link).unwrap(),
        Path::new(env!("CARGO_BIN_EXE_orch"))
            .canonicalize()
            .unwrap()
    );
    assert!(!root.join(".orch/releases").exists());
    assert!(!fs::read_to_string(config).unwrap().contains("providers"));
    check_refusals(&root, &repo);
}

fn check_refusals(root: &Path, repo: &Path) {
    let mut cmd = start(root);
    cmd.env("ORCH_REPO_URL", "/wrong/repository");
    rejects(&cmd.output().unwrap(), "different origin");
    fs::write(repo.join("README.md"), "mine").unwrap();
    rejects(&cmd.output().unwrap(), "local changes");
    assert_eq!(fs::read_to_string(repo.join("README.md")).unwrap(), "mine");
}

#[test]
fn bootstrap_failures_leave_no_install() {
    let tmp = home();
    let root = tmp.path();
    let empty = root.join("empty");
    rejects(
        &start(root).env("PATH", root.join("bin")).output().unwrap(),
        "git not found",
    );
    fs::create_dir(&empty).unwrap();
    rejects(
        &start(root)
            .env("ORCH_INSTALL_DIR", &empty)
            .output()
            .unwrap(),
        "not a git clone",
    );
    rejects(
        &start(root)
            .env("ORCH_REPO_URL", root.join("absent"))
            .env("TMPDIR", &empty)
            .output()
            .unwrap(),
        "git clone",
    );
    assert_eq!(fs::read_dir(empty).unwrap().count(), 0);
    for args in [&["--env", "invalid"][..], &["--no-env"]] {
        assert!(!start(root).args(args).output().unwrap().status.success());
    }
    assert!(!root.join(".orch").exists());
}

#[test]
fn selected_clone_survives_failed_inventory() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    let mut cmd = start(&root);
    cmd.env("ORCH_INSTALL_DIR", "~/selected");
    succeeds(&mut cmd);
    let manifest = root.join(".orch/setup/links");
    let original = fs::read(&manifest).unwrap();
    let git = root.join("bin/git");
    fs::write(
        &git,
        "#!/bin/sh\ncase \"$*\" in *' diff --raw '*) exit 1;; esac\nexec /usr/bin/git \"$@\"\n",
    )
    .unwrap();
    fs::set_permissions(&git, fs::Permissions::from_mode(0o700)).unwrap();
    cmd.args(["--links-only", "--env", "herdr"]);
    rejects(&cmd.output().unwrap(), "git diff");
    assert_eq!(fs::read(&manifest).unwrap(), original);
    let checkout = root.join("selected");
    let result = Command::new("git")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &root)
        .current_dir(&checkout)
        .args(["update-index", "--skip-worktree", "install-paths"])
        .status()
        .unwrap();
    assert!(result.success());
    fs::remove_file(checkout.join("install-paths")).unwrap();
    rejects(&cmd.output().unwrap(), "install-paths");
    assert_eq!(fs::read(&manifest).unwrap(), original);
    assert!(root.join(".local/bin/orch-settings").is_symlink());
}

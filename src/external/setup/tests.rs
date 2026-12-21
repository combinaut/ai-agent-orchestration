use super::*;
use tempfile::{TempDir, tempdir};

struct Repo(TempDir);

impl Repo {
    fn new() -> Self {
        let repo = Self(tempdir().unwrap());
        git(repo.path(), &["init", "-b", "main"]).unwrap();
        repo.commit("base");
        git(repo.path(), &["remote", "add", "origin", "."]).unwrap();
        git(
            repo.path(),
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        )
        .unwrap();
        git(repo.path(), &["branch", "-u", "origin/main"]).unwrap();
        repo
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn commit(&self, message: &str) {
        git(
            self.path(),
            &[
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--no-gpg-sign",
                "--allow-empty",
                "-m",
                message,
            ],
        )
        .unwrap();
    }
}

#[test]
fn repo_fixtures_are_unique_and_removed() {
    let first = Repo::new();
    let second = Repo::new();
    let first_path = first.path().to_owned();
    let second_path = second.path().to_owned();
    assert_ne!(first_path, second_path);
    drop(first);
    assert!(!first_path.exists());
    assert!(second_path.is_dir());
    drop(second);
    assert!(!second_path.exists());
}

#[test]
fn unpublished_commit_blocks_update() {
    let repo = Repo::new();
    assert_eq!(checkout(repo.path()).unwrap(), Checkout::Current);
    repo.commit("local");
    assert_eq!(checkout(repo.path()).unwrap(), Checkout::Unpublished);
}

#[test]
fn hardlinked_instructions_skip_codex() {
    let repo = tempdir().unwrap();
    let layout = Layout {
        home: repo.path().to_owned(),
        codex: repo.path().join(".codex"),
        ..Layout::default()
    };
    let codex = layout.codex.join("AGENTS.md");
    let claude = layout.claude().join("CLAUDE.md");
    fs::create_dir(&layout.codex).unwrap();
    fs::create_dir(layout.claude()).unwrap();
    fs::create_dir(repo.path().join("snippets")).unwrap();
    fs::write(
        repo.path().join("snippets/CLAUDE.md.snippet"),
        "start\nend\n",
    )
    .unwrap();
    fs::write(&claude, "personal").unwrap();
    fs::hard_link(claude, &codex).unwrap();
    let source = Source {
        root: repo.path().to_owned(),
        revision: "HEAD",
    };
    let rules = files::rules(&layout, &source, &Inventory::default()).unwrap();
    assert!(rules.unsafe_rules.contains(&codex));
}

#[test]
fn lock_detects_live_and_dead_owners() {
    let repo = tempdir().unwrap();
    let live = repo.path().join("live");
    let dead = repo.path().join("dead");
    let pid = std::process::id();
    std::os::unix::fs::symlink(pid.to_string(), &live).unwrap();
    std::os::unix::fs::symlink("99999999", &dead).unwrap();
    assert_eq!(machine::lock(&live).unwrap(), Some(pid));
    assert_eq!(machine::lock(&dead).unwrap(), None);
}

fn fake_herdr(root: &Path, server: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let bin = root.join("herdr");
    fs::write(
        &bin,
        format!(
            r#"#!/bin/sh
case "$*" in
    'workspace list') {server} ;;
    'workspace list'*) echo 'Usage: herdr workspace list' >&2; exit 2 ;;
    'plugin list --json') cat "${{0%/*}}/plugins.json" ;;
    *) exit 2 ;;
esac
"#
        ),
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    bin
}

#[test]
fn managed_radar_requires_a_local_directory_on_herdr_0_9_5() {
    use crate::domain::setup::Sidebar;

    let repo = tempdir().unwrap();
    let layout = Layout {
        home: repo.path().to_owned(),
        ..Layout::default()
    };
    let runtime = layout.claude().join("herdr-radar-runtime");
    fs::create_dir_all(&runtime).unwrap();
    let physical = runtime.canonicalize().unwrap();
    let mut listing = serde_json::json!({"result": {"plugins": [{
        "plugin_id": "hhdebb.herdr-radar",
        "source": {"kind": "local"},
        "plugin_root": physical
    }]}});
    fs::write(repo.path().join("plugins.json"), listing.to_string()).unwrap();
    let bin = fake_herdr(repo.path(), "exit 0");
    assert_eq!(
        machine::sidebar(&layout, &bin).unwrap(),
        Sidebar::ManagedRadar
    );
    let saved = layout.claude().join("saved");
    fs::rename(&runtime, &saved).unwrap();
    std::os::unix::fs::symlink(&saved, runtime).unwrap();
    listing["result"]["plugins"][0]["plugin_root"] =
        serde_json::json!(saved.canonicalize().unwrap());
    fs::write(repo.path().join("plugins.json"), listing.to_string()).unwrap();
    assert_eq!(
        machine::sidebar(&layout, &bin).unwrap(),
        Sidebar::LocalRadar
    );
}

#[test]
fn workspace_probe_distinguishes_offline_from_failure() {
    use crate::domain::setup::Sidebar;

    let repo = tempdir().unwrap();
    let layout = Layout {
        home: repo.path().to_owned(),
        ..Layout::default()
    };
    let bin = fake_herdr(repo.path(), "echo server_not_running; exit 1");
    assert_eq!(machine::sidebar(&layout, &bin).unwrap(), Sidebar::Ready);
    fake_herdr(repo.path(), "echo 'socket permission denied' >&2; exit 2");
    let error = machine::sidebar(&layout, &bin).unwrap_err().to_string();
    assert!(error.contains("cannot check Herdr server (exit status: 2)"));
    assert!(error.contains("socket permission denied"));
}
mod conversions_test;
mod writes;

#[test]
fn rejects_foreign_upstream_without_changing_head() {
    let repo = Repo::new();
    let path = repo.path();
    let head = git(path, &["rev-parse", "HEAD"]).unwrap();
    git(path, &["remote", "add", "foreign", "."]).unwrap();
    git(path, &["update-ref", "refs/remotes/foreign/main", "HEAD"]).unwrap();
    git(path, &["branch", "-u", "foreign/main"]).unwrap();
    assert_eq!(checkout(path).unwrap(), Checkout::NoUpstream);
    assert_eq!(git(path, &["rev-parse", "HEAD"]).unwrap(), head);
}

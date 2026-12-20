use super::*;

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let root = env::temp_dir().join(format!("orch-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let repo = Self(root);
        git(&repo.0, &["init", "-b", "main"]).unwrap();
        repo.commit("base");
        git(&repo.0, &["remote", "add", "origin", "."]).unwrap();
        git(&repo.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]).unwrap();
        git(&repo.0, &["branch", "-u", "origin/main"]).unwrap();
        repo
    }

    fn commit(&self, message: &str) {
        git(
            &self.0,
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

impl Drop for Repo {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn unpublished_commit_blocks_update() {
    let repo = Repo::new("unpublished");
    assert_eq!(checkout(&repo.0).unwrap(), Checkout::Current);
    repo.commit("local");
    assert_eq!(checkout(&repo.0).unwrap(), Checkout::Unpublished);
}

#[test]
fn hardlinked_instructions_skip_codex() {
    let repo = Repo::new("alias");
    let layout = Layout {
        home: repo.0.clone(),
        codex: repo.0.join(".codex"),
        ..Layout::default()
    };
    let codex = layout.codex.join("AGENTS.md");
    let claude = layout.claude().join("CLAUDE.md");
    fs::create_dir(&layout.codex).unwrap();
    fs::create_dir(layout.claude()).unwrap();
    fs::create_dir(repo.0.join("snippets")).unwrap();
    fs::write(repo.0.join("snippets/CLAUDE.md.snippet"), "start\nend\n").unwrap();
    fs::write(&claude, "personal").unwrap();
    fs::hard_link(claude, &codex).unwrap();
    let source = Source {
        root: repo.0.clone(),
        revision: "HEAD",
    };
    let rules = files::rules(&layout, &source, &Inventory::default()).unwrap();
    assert!(rules.unsafe_rules.contains(&codex));
}

#[test]
fn lock_detects_live_and_dead_owners() {
    let repo = Repo::new("lock");
    let live = repo.0.join("live");
    let dead = repo.0.join("dead");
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

    let repo = Repo::new("radar");
    let layout = Layout {
        home: repo.0.clone(),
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
    fs::write(repo.0.join("plugins.json"), listing.to_string()).unwrap();
    let bin = fake_herdr(&repo.0, "exit 0");
    assert_eq!(
        machine::sidebar(&layout, &bin).unwrap(),
        Sidebar::ManagedRadar
    );
    let saved = layout.claude().join("saved");
    fs::rename(&runtime, &saved).unwrap();
    std::os::unix::fs::symlink(&saved, runtime).unwrap();
    listing["result"]["plugins"][0]["plugin_root"] =
        serde_json::json!(saved.canonicalize().unwrap());
    fs::write(repo.0.join("plugins.json"), listing.to_string()).unwrap();
    assert_eq!(machine::sidebar(&layout, &bin).unwrap(), Sidebar::Ready);
}

#[test]
fn workspace_probe_distinguishes_offline_from_failure() {
    use crate::domain::setup::Sidebar;

    let repo = Repo::new("workspace-probe");
    let layout = Layout {
        home: repo.0.clone(),
        ..Layout::default()
    };
    let bin = fake_herdr(&repo.0, "echo server_not_running; exit 1");
    assert_eq!(machine::sidebar(&layout, &bin).unwrap(), Sidebar::Ready);
    fake_herdr(&repo.0, "echo 'socket permission denied' >&2; exit 2");
    let error = machine::sidebar(&layout, &bin).unwrap_err().to_string();
    assert!(error.contains("cannot check Herdr server"));
    assert!(error.contains("socket permission denied"));
}

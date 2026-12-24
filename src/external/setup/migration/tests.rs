use super::*;
use crate::{
    domain::setup::{Action, Facts, config::prepare},
    external::setup::apply::Writer,
};
use std::fs;

fn fixture(home: &Path) -> Facts {
    let mut f = Facts::default();
    f.layout.home = home.into();
    f.layout.orch = home.join(".orch");
    f.settings.path = home.join("config");
    f
}
fn convert(home: &Path, text: &str) -> Facts {
    let mut facts = fixture(home);
    facts
        .settings
        .convert(home, &home.join("old.env"), text, |key| {
            (key == "USER_FOR_TEST").then(|| "config-user".into())
        })
        .unwrap();
    locate(&mut facts.settings).unwrap();
    facts
}
fn apply(f: &Facts) {
    let actions = f
        .settings
        .snippet_paths(&f.layout.orch)
        .into_iter()
        .map(Action::Write)
        .collect::<Vec<_>>();
    let mut writer = Writer::new(f, &actions, "").unwrap();
    for action in &actions {
        writer.execute(action).unwrap();
    }
}
const OLD: &str = r#"# Watched repos
ORCH_PR_AUTHOR="$USER_FOR_TEST"
ORCH_PR_SINCE="2026-01-01"
ORCH_PATH="$HOME/bin:/usr/bin"
ORCH_V2_PR_SCOPE="org:acme"
ORCH_SOMETHING_ELSE=x
ORCH_PR_REPOS="acme/webapp acme/tools"
ORCH_GIT_WATCH_REPOS="$HOME/clone"
ORCH_WATCHERS_PRIMARY_REPO="acme/webapp"
ORCH_BIG_REPO_REMOTES="acme/webapp"
ORCH_LEGACY_REPOS="acme/webapp"
ORCH_LEGACY_EXTRA_PATTERN="old-widget"
ORCH_LEGACY_EXEMPT_PATHS="a.js b.js"
ORCH_MERGE_GATE_CHECKS="Gate A|Gate B|"
ORCH_FOCUS_PATTERN="billing"
ORCH_FOCUS_ARCHITECT="Billing"
false"#;
fn clone_repo(home: &Path) -> PathBuf {
    let dir = home.join("clone");
    fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]).unwrap();
    git(
        &dir,
        &["remote", "add", "origin", "git@github.com:acme/webapp.git"],
    )
    .unwrap();
    dir
}
#[test]
fn global_conversion() {
    let tmp = tempfile::tempdir().unwrap();
    let f = convert(tmp.path(), OLD);
    let text = prepare(&f.settings, "", Some(OLD)).unwrap();
    assert!(text.starts_with("# Watched repos\n"));
    let doc = text.parse::<toml::Table>().unwrap();
    assert_eq!(doc["pr"]["author"].as_str(), Some("config-user"));
    assert_eq!(doc["pr"]["since"].as_str(), Some("2026-01-01"));
    assert_eq!(doc["watchers"]["pr_scope"].as_str(), Some("org:acme"));
    assert_eq!(
        doc["watchers"]["path"][0].as_str().unwrap(),
        tmp.path().join("bin").to_str().unwrap()
    );
    assert!(!text.contains("big_repo") && !text.contains("merge_gate_checks"));
    let notes = f.settings.notices.join("\n");
    assert!(notes.contains("renamed ORCH_V2_PR_SCOPE"));
    assert!(notes.contains("not converted (unknown keys): ORCH_SOMETHING_ELSE"));
}
#[test]
fn invalid_input() {
    let tmp = tempfile::tempdir().unwrap();
    let mut f = fixture(tmp.path());
    for (bad, problem) in [
        ("exit 0\nORCH_PR_REPOS=a/b", "stops before its end"),
        ("if then", "bash syntax error"),
        ("ORCH_LEGACY_REPOS='../bad'", "invalid repo name"),
    ] {
        let text = format!("ORCH_PR_AUTHOR=me\n{bad}");
        let err = f
            .settings
            .migrate(tmp.path(), Path::new("bad.env"), &text)
            .unwrap_err();
        assert!(err.to_string().contains(problem));
        assert!(!f.settings.path.exists());
        assert!(f.settings.migration.is_none());
    }
}
#[test]
fn layers_and_conflicts() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let dir = clone_repo(home);
    let path = dir.join(LOCAL);
    apply(&convert(home, OLD));
    check_values(&path);
    let snippets = home.join(".orch/repo-snippets/acme");
    assert_eq!(
        read(&snippets.join("tools.toml")).unwrap().trim(),
        "# Repo settings for acme/tools, converted from orchestration.env.\n\n[audit]\nmerge_gate_checks = [\"Gate A\", \"Gate B\"]"
    );
    apply(&convert(home, OLD));
    assert_eq!(
        read(&dir.join(".git/info/exclude"))
            .unwrap()
            .matches(LOCAL)
            .count(),
        1
    );
    assert!(!snippets.join("webapp.toml").exists());
    fs::write(&path, "focus.pattern='mine'").unwrap();
    apply(&convert(home, OLD));
    assert_eq!(read(&path).unwrap(), "focus.pattern='mine'");
    assert!(snippets.join("webapp.toml").exists());
}
#[test]
fn ignored_personal_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = clone_repo(tmp.path());
    fs::write(dir.join(".gitignore"), LOCAL).unwrap();
    let exclude = dir.join(".git/info/exclude");
    let before = fs::read(&exclude).ok();
    apply(&convert(tmp.path(), OLD));
    assert_eq!(fs::read(exclude).ok(), before);
    assert!(dir.join(LOCAL).exists());
}
#[test]
fn distinct_paths() {
    let tmp = tempfile::tempdir().unwrap();
    apply(&convert(
        tmp.path(),
        "ORCH_BIG_REPO_REMOTES=acme/web-app\nORCH_LEGACY_REPOS=acme-web/app",
    ));
    let root = tmp.path().join(".orch/repo-snippets");
    let a = read(&root.join("acme/web-app.toml")).unwrap();
    let b = read(&root.join("acme-web/app.toml")).unwrap();
    assert!(a.contains("big_repo = true") && !a.contains("scan"));
    assert!(b.contains("scan = true") && !b.contains("big_repo"));
}
mod worktrees;
fn check_values(path: &Path) {
    let values = repo(LOCAL, &read(path).unwrap(), true).unwrap();
    assert_eq!(values["ORCH_BIG_REPO"], "1");
    assert_eq!(values["ORCH_MERGE_GATE_CHECKS"], "Gate A|Gate B");
    assert_eq!(values["ORCH_FOCUS_PATTERN"], "billing");
    assert_eq!(values["ORCH_FOCUS_ARCHITECT"], "Billing");
    assert_eq!(values["ORCH_LEGACY_SCAN"], "1");
    assert_eq!(values["ORCH_LEGACY_EXEMPT"], "a.js b.js");
    assert_eq!(
        values["ORCH_LEGACY_RULES"],
        r#"[{"kind":"LEGACY","pattern":"old-widget","paths":["**"]}]"#
    );
}

#[test]
fn origin_and_upstream() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = clone_repo(tmp.path());
    git(
        &dir,
        &["remote", "add", "upstream", "https://github.com/acme/tools"],
    )
    .unwrap();
    apply(&convert(tmp.path(), OLD));
    check_values(&dir.join(LOCAL));
    assert!(
        tmp.path()
            .join(".orch/repo-snippets/acme/tools.toml")
            .is_file()
    );
}

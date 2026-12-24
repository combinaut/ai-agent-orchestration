use super::*;
use crate::domain::setup::{Action, config::prepare, plan};

const PERSONAL: &str = ".orchestration.local.toml";
const OLD: &str =
    "# mine\n[legacy]\nscan = true\nextra_pattern = \"uber-select\"\nexempt_paths = [\"a.js\"]\n";
const NEW: &str = "# mine\n[legacy]\nscan = true\nexempt = [\"a.js\"]\n\n[[legacy.rules]]\nkind = \"LEGACY\"\npattern = \"uber-select\"\npaths = [\"**\"]\n";

fn facts(home: &Path, text: &str) -> Facts {
    let mut f = Facts::default();
    f.layout.home = home.into();
    f.layout.orch = home.join(".orch");
    f.layout.codex = home.join(".codex");
    let config = home.join("global.toml");
    fs::write(&config, text).unwrap();
    f.settings = Settings::parse(config, text).unwrap();
    f
}
fn save(f: &Facts, path: &Path) {
    let saved = f.layout.claude().join("coordinator/open-work.json");
    fs::create_dir_all(saved.parent().unwrap()).unwrap();
    fs::write(
        saved,
        serde_json::json!({"repos":[],"clones":[path]}).to_string(),
    )
    .unwrap();
}

fn apply_changes(f: &mut Facts) {
    conversions::collect(&f.layout, &mut f.settings).unwrap();
    let actions = plan(f);
    let original = read(&f.settings.path).unwrap();
    let text = prepare(&f.settings, &original, None).unwrap();
    let mut writer = apply::Writer::new(f, &actions, &text).unwrap();
    writer.original = Some(&original);
    for action in &actions {
        if let Action::Write(path) = action
            && (path == &f.settings.path || f.settings.conversions.contains_key(path))
        {
            writer.execute(action).unwrap();
        }
    }
}

#[test]
fn saved_worktree_main_and_snippets() {
    let home = tempdir().unwrap();
    let repo = Repo::new();
    let mut f = facts(home.path(), "");
    let side = home.path().join("side tree");
    git(
        repo.path(),
        &["worktree", "add", "-q", "--detach", side.to_str().unwrap()],
    )
    .unwrap();
    save(&f, &side);
    let snippet = f.layout.orch.join("repo-snippets/acme/tools.toml");
    fs::create_dir_all(snippet.parent().unwrap()).unwrap();
    fs::write(&snippet, "[legacy]\nexempt_paths = [\"b.js\"]\n").unwrap();
    let paths = [side.join(PERSONAL), repo.path().join(PERSONAL)];
    for path in &paths {
        fs::write(path, OLD).unwrap();
    }
    assert_eq!(machine::first_repo(&f.layout).unwrap(), Some(side));
    apply_changes(&mut f);
    for path in paths {
        assert_eq!(read(&path).unwrap(), NEW);
    }
    assert_eq!(read(&snippet).unwrap(), "[legacy]\nexempt = [\"b.js\"]\n");
    f.settings.conversions.clear();
    conversions::collect(&f.layout, &mut f.settings).unwrap();
    assert_eq!(f.settings.conversions.len(), 0);
}

#[test]
fn retired_watch_list_and_mapped_clones() {
    let home = tempdir().unwrap();
    let repo = Repo::new();
    let path = repo.path().join(PERSONAL);
    for text in [
        format!("audit.git_watch_repos=['{}']", repo.path().display()),
        format!("legacy.map_repo='{}'", repo.path().display()),
        "legacy.map_repo='${HOME}/mapped'\npr_tabs.topics=[]".into(),
    ] {
        let mut f = facts(home.path(), &text);
        let mapped = home.path().join("mapped");
        if !mapped.exists() {
            std::os::unix::fs::symlink(repo.path(), mapped).unwrap();
        }
        fs::write(&path, OLD).unwrap();
        apply_changes(&mut f);
        assert_eq!(read(&path).unwrap(), NEW);
        let updated = read(&f.settings.path).unwrap();
        assert!(!updated.contains("topics") && !updated.contains("git_watch_repos"));
    }
}

#[test]
fn conflicts_preserve_sources_and_discovery() {
    let home = tempdir().unwrap();
    let repo = Repo::new();
    let path = repo.path().join(PERSONAL);
    let config = format!("audit.git_watch_repos=['{}']", repo.path().display());
    let mut f = facts(home.path(), &config);
    for text in [
        "legacy.extra_pattern='('",
        "[legacy]\nexempt=['a']\nexempt_paths=['b']",
    ] {
        fs::write(&path, text).unwrap();
        let err = conversions::collect(&f.layout, &mut f.settings).unwrap_err();
        assert!(err.to_string().contains("cannot convert"));
        assert_eq!(read(&path).unwrap(), text);
        assert_eq!(read(&f.settings.path).unwrap(), config);
    }
    save(&f, repo.path());
    fs::write(&path, "heavy_slots.max=2").unwrap();
    let error = machine::first_repo(&f.layout).unwrap_err().to_string();
    assert!(
        error.contains("heavy_slots.max: is a global setting"),
        "{error}"
    );
    fs::write(&path, "legacy.scan=false").unwrap();
    assert_eq!(machine::first_repo(&f.layout).unwrap(), None);
}

use super::{Command, Path, fs, git};
const LEGACY_FAILURE: i32 = 1;

const FILE: &str = ".orchestration.toml";
const RULE: &str = "[legacy]\nexempt=['vendor/**']\n[[legacy.rules]]\nkind='OLD'\npattern='file-name'\npaths=['**/*.rb']";

fn commit(root: &Path, text: &str) {
    fs::write(root.join(FILE), text).unwrap();
    git(root, &["add", ".orchestration.toml", "app", "vendor"]);
    git(
        root,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "rules",
        ],
    );
}
fn map(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear()
        .current_dir(root)
        .env("HOME", root)
        .env("PATH", "/usr/bin:/bin")
        .env("ORCH_LEGACY_MAP_OUT", "out/map.tsv")
        .args(["legacy", "map"]);
    cmd
}
fn fixture(root: &Path) -> Command {
    git(root, &["init", "-q", "-b", "main"]);
    for dir in ["app", "vendor"] {
        fs::create_dir(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("a.rb"), "file-name").unwrap();
    }
    fs::write(root.join("app/b.rb"), "env-name").unwrap();
    commit(root, RULE);
    git(root, &["clone", "-q", ".", "clone"]);
    let mut cmd = map(root);
    cmd.env("ORCH_LEGACY_MAP_REPO", "clone");
    cmd
}

fn success(cmd: &mut Command) {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn failure(cmd: &mut Command, reason: &str) {
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(LEGACY_FAILURE));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(reason),
        "{out:?}"
    );
}

#[test]
fn committed_map() {
    let h = tempfile::tempdir().unwrap();
    let root = h.path();
    failure(&mut map(root), "usage: orch legacy map");
    let mut cmd = fixture(root);
    fs::write(root.join("clone/app/new.rb"), "file-name").unwrap();
    fs::write(root.join("clone/app/a.rb"), "changed").unwrap();
    fs::write(root.join("clone").join(FILE), "legacy.rules=[]").unwrap();
    let path = root.join("out/map.tsv");
    success(&mut cmd);
    assert_eq!(fs::read_to_string(&path).unwrap(), "OLD\tapp/a.rb\n");
    fs::write(root.join("app/new.rb"), "file-name").unwrap();
    commit(root, &RULE.replace("OLD", "NEW"));
    success(&mut cmd);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "NEW\tapp/a.rb\nNEW\tapp/new.rb\n"
    );
}

#[test]
fn exported_rules() {
    let h = tempfile::tempdir().unwrap();
    let root = h.path();
    let mut cmd = fixture(root);
    let path = root.join("out/map.tsv");
    success(&mut cmd);
    assert_eq!(fs::read_to_string(&path).unwrap(), "OLD\tapp/a.rb\n");
    success(cmd.env(
        "ORCH_LEGACY_RULES",
        r#"[{"kind":"ENV","pattern":"env-name","paths":["**"]}]"#,
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), "ENV\tapp/b.rb\n");
    let out = cmd.env("ORCH_LEGACY_RULES", "").output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing to map"));
    assert_eq!(fs::read_to_string(path).unwrap(), "ENV\tapp/b.rb\n");
}

#[test]
fn preserves_map() {
    let h = tempfile::tempdir().unwrap();
    let root = h.path();
    let mut cmd = fixture(root);
    let folder = root.join("out");
    let path = folder.join("map.tsv");
    fs::create_dir_all(&path).unwrap();
    assert!(!cmd.output().unwrap().status.success());
    assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
    fs::remove_dir(&path).unwrap();
    fs::write(&path, "keep").unwrap();
    let personal = root.join("clone/.orchestration.local.toml");
    fs::write(&personal, "legacy.extra_pattern='x'").unwrap();
    failure(
        &mut cmd,
        "legacy.extra_pattern: was removed; run orch setup to convert it to [[legacy.rules]]",
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep");
    fs::remove_file(personal).unwrap();
    commit(root, &RULE.replace("file-name", "("));
    failure(
        &mut cmd,
        "legacy.rules[1] (OLD): pattern is not a valid rg regex",
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "keep");
}

#[test]
fn scan_reports_github_failure() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let root = home.path();
    let gh = root.join("gh");
    fs::write(&gh, "#!/bin/sh\necho 'HTTP 502' >&2\nexit 1\n").unwrap();
    fs::set_permissions(gh, fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    cmd.env_clear().env("HOME", root).env("PATH", root).args([
        "legacy",
        "scan",
        "7",
        "owner/product",
    ]);
    failure(&mut cmd, "legacy-scan failed: HTTP 502");
}

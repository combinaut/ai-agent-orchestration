use super::{Path, command, fs, home, install, install_env};
use std::os::unix::fs::MetadataExt;

fn snapshot(root: &Path) -> Vec<(std::path::PathBuf, u64, i64, i64, u32, u64)> {
    walkdir::WalkDir::new(root)
        .sort_by_file_name()
        .into_iter()
        .map(|entry| {
            let row = entry.unwrap();
            let meta = row.metadata().unwrap();
            (
                row.into_path(),
                meta.ino(),
                meta.mtime(),
                meta.mtime_nsec(),
                meta.mode(),
                meta.len(),
            )
        })
        .collect()
}

fn preview(root: &Path, adapter: &str, args: &[&str], expected: i32) -> String {
    let before = snapshot(root);
    let out = command(root, false, adapter)
        .arg("plan")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(expected),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(before, snapshot(root));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn preview_matches_install_and_repeat() {
    let tmp = home();
    let root = tmp.path();
    preview(root, "none", &["--links-only"], 1);
    let plan = preview(root, "none", &[], 0);
    assert!(plan.contains("clone\t") && plan.contains("merge\t"));
    install(root, false);
    let mut links = std::collections::BTreeSet::new();
    for row in plan.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let path = Path::new(fields[1]);
        match fields[0] {
            "link" => {
                assert_eq!(fs::read_link(path).unwrap(), Path::new(fields[2]));
                links.insert(fields[1]);
            }
            "mkdir" | "clone" | "activate" => assert!(path.is_dir(), "{row}"),
            "write" | "merge" => assert!(path.is_file(), "{row}"),
            "backup" | "relocate" | "note" => (),
            _ => panic!("{row}"),
        }
    }
    let manifest = fs::read_to_string(root.join(".orch/setup/links")).unwrap();
    assert_eq!(links, manifest.lines().collect());
    assert_eq!(preview(root, "none", &[], 0), "");
    install(root, false);
    assert_eq!(preview(root, "none", &[], 0), "");
}

#[test]
fn retired_setting_rewrite_preserves_personal_text_without_backup() {
    let tmp = home();
    let root = tmp.path();
    install(root, false);
    let config = root.join(".orch/settings.toml");
    fs::write(
        &config,
        "# personal\n[statusline]\nblocks = []\n[audit]\ngit_watch_repos = []\n",
    )
    .unwrap();
    let plan = preview(root, "none", &[], 0);
    assert!(
        plan.contains(&format!("write\t{}", config.display())),
        "{plan}"
    );
    assert!(!plan.contains(&format!("backup\t{}", config.display())));
    install(root, false);
    let text = fs::read_to_string(config).unwrap();
    assert!(text.contains("# personal") && !text.contains("git_watch_repos"));
}

#[test]
fn invalid_open_work_does_not_change_plan_or_apply() {
    let tmp = home();
    let root = tmp.path();
    install(root, false);
    let file = root.join(".orch/state/open-work/open-work.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let expected = preview(root, "none", &[], 0);
    for data in ["{", "{}"] {
        fs::write(&file, data).unwrap();
        assert_eq!(preview(root, "none", &[], 0), expected);
        install(root, false);
        assert_eq!(fs::read_to_string(&file).unwrap(), data);
    }
}

const HERDR: &str = r#"#!/bin/sh
case "$*" in
 --version) echo 'herdr 0.9.5';;
 "server reload-config") exit 1;;
 'workspace list') test -f "$HOME/bin/live" || { echo server_not_running >&2; exit 1; };;
 'plugin list --json') cat "$HOME/bin/plugins";;
 'plugin action invoke '*) echo '{"result":{"log":{"log_id":1}}}';;
 'plugin log list '*) echo '{"result":{"logs":[{"log_id":1,"status":"succeeded"}]}}';;
 'plugin unlink hhdebb.herdr-radar') echo "$*" > "$HOME/bin/unlinked";;
esac
exit 0
"#;

#[test]
fn managed_radar_retires_only_with_live_sidebar() {
    let tmp = home();
    let root = tmp.path();
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    let runtime = root.join(".claude/herdr-radar-runtime");
    fs::create_dir(&runtime).unwrap();
    let listing = serde_json::json!({"result":{"plugins":[{
        "plugin_id":"hhdebb.herdr-radar","source":{"kind":"local"},
        "plugin_root":runtime.canonicalize().unwrap()
    }]}});
    fs::write(root.join("bin/plugins"), listing.to_string()).unwrap();
    let retire = "unlink-plugin-after-sidebar-start\thhdebb.herdr-radar";
    assert!(!preview(root, "herdr", &[], 0).contains(retire));
    fs::write(root.join("bin/live"), "").unwrap();
    assert!(preview(root, "herdr", &[], 0).contains(retire));
    install_env(root, false, "herdr");
    assert_eq!(
        fs::read_to_string(root.join("bin/unlinked")).unwrap(),
        "plugin unlink hhdebb.herdr-radar\n"
    );
}

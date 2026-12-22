use super::{runtime::*, *};

const HERDR: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/calls"
case "$*" in
 --version) echo "herdr ${VERSION:-0.9.5}";;
 'plugin list --json') cat "$HOME/plugins";;
 'plugin list') cat "$HOME/linked" 2>/dev/null || :;;
 'plugin link '*agents-plugin)
   if test "$FAIL" = link; then echo 'link failed' >&2; exit 1; fi
   echo "- combinaut.agents [local:$3]" > "$HOME/linked";;
 'plugin action invoke '*) echo '{"result":{"log":{"log_id":1}}}';;
 'plugin log list '*)
   if test "$FAIL" = action; then echo '{"result":{"logs":[{"log_id":1,"status":"failed","error":"No module named tomllib"}]}}'
   else echo '{"result":{"logs":[{"log_id":1,"status":"succeeded"}]}}'; fi;;
 'plugin unlink hhdebb.herdr-radar'|'plugin uninstall hhdebb.herdr-radar')
   echo '{"result":{"plugins":[]}}' > "$HOME/plugins";;
esac
exit 0
"#;

fn prepare(root: &Path, kind: &str, managed: bool) -> Command {
    fixture(root);
    file(&root.join("bin/herdr"), HERDR);
    let radar = root.join(if managed {
        ".claude/herdr-radar-runtime"
    } else {
        "user plugin"
    });
    fs::create_dir(&radar).unwrap();
    let listing = serde_json::json!({"result":{"plugins":[{"plugin_id":"hhdebb.herdr-radar","source":{"kind":kind},"plugin_root":radar.canonicalize().unwrap()}]}});
    fs::write(root.join("plugins"), listing.to_string()).unwrap();
    setup(root)
}

fn calls(root: &Path) -> String {
    let path = root.join("calls");
    let log = fs::read_to_string(&path).unwrap();
    fs::write(path, "").unwrap();
    log
}

#[test]
fn managed_upgrade_and_failed_sidebar() {
    let tmp = home();
    let root = tmp.path();
    let mut cmd = prepare(root, "local", true);
    let msg = run(cmd.env("VERSION", "0.9.4"), true);
    assert!(msg.contains("sidebar needs Herdr 0.9.5"));
    assert!(!calls(root).contains("agents-plugin"));
    cmd.env_remove("VERSION");
    for (fail, msg) in [("link", "link failed"), ("action", "failed or timed out")] {
        let out = run(cmd.env("FAIL", fail), false);
        assert!(out.contains(msg), "{out}");
        assert!(!calls(root).contains("hhdebb.herdr-radar"));
    }
    run(cmd.env_remove("FAIL"), true);
    check_retirement(root);
    run(&mut cmd, true);
    let log = calls(root);
    assert!(
        !log.contains("agents-plugin") && !log.contains("hhdebb.herdr-radar"),
        "{log}"
    );
}

#[test]
fn unattended_and_failed_starts_keep_user_radar() {
    for (kind, verb) in [("github", "uninstall"), ("local", "unlink")] {
        let tmp = home();
        let root = tmp.path();
        let mut cmd = prepare(root, kind, false);
        let out = run(cmd.env("FAIL", "action"), false);
        assert!(!out.contains("Remove Radar now?") && !calls(root).contains("hhdebb.herdr-radar"));
        let out = run(cmd.env_remove("FAIL"), true);
        assert!(!out.contains("Remove Radar now?"));
        assert!(
            out.contains("hhdebb.herdr-radar.unconfigure")
                && out.contains(&format!("plugin {verb} hhdebb.herdr-radar")),
            "{out}"
        );
        assert!(!calls(root).contains("hhdebb.herdr-radar"));
        assert!(root.join("user plugin").is_dir());
    }
}

#[test]
fn relative_path_executable_wins_over_exported_function() {
    let tmp = home();
    let root = tmp.path();
    let mut cmd = prepare(root, "local", false);
    cmd.current_dir(root)
        .env("PATH", "bin:/usr/bin:/bin")
        .env("BASH_FUNC_herdr%%", "() { touch \"$HOME/function\"; }");
    run(&mut cmd, true);
    assert!(calls(root).contains("plugin link"));
    assert!(!root.join("function").exists());
}

#[test]
fn interpreter_fallback_and_https_without_gh() {
    let tmp = home();
    let root = tmp.path();
    fixture(root);
    fs::remove_file(root.join("bin/gh")).unwrap();
    stub_clone(root);
    fs::write(
        root.join(".claude/orchestration.toml"),
        "install.repo_path='~/custom'\n",
    )
    .unwrap();
    let mut cmd = setup(root);
    cmd.env("PATH", root.join("bin"))
        .env("ORCH_ENV", "none")
        .env_remove("ORCH_REPO_URL");
    let text = run(&mut cmd, true);
    assert!(
        text.contains("no gh") && root.join("custom").is_dir(),
        "{text}"
    );
    assert!(
        fs::read_to_string(root.join("url"))
            .unwrap()
            .starts_with("https://github.com/")
    );
}
#[path = "radar/consent.rs"]
mod consent;

fn stub_clone(root: &Path) {
    file(
        &root.join("bin/git"),
        r#"#!/bin/sh
if test "$1" = clone; then
  echo "$4" > "$HOME/url"
  exec /usr/bin/git clone -q -- "$HOME/source" "$5"
fi
exec /usr/bin/git "$@"
"#,
    );
}

fn check_retirement(root: &Path) {
    let log = calls(root);
    let actions = log
        .lines()
        .filter(|s| s.contains("invoke") || s.contains("plugin unlink"))
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        [
            "plugin action invoke combinaut.agents.start",
            "plugin action invoke hhdebb.herdr-radar.unconfigure",
            "plugin unlink hhdebb.herdr-radar",
            "plugin action invoke combinaut.agents.configure"
        ]
    );
}

#[test]
fn failed_first_start_resumes_after_activation() {
    let tmp = home();
    let root = tmp.path();
    let mut cmd = prepare(root, "local", false);
    fs::write(root.join("plugins"), r#"{"result":{"plugins":[]}}"#).unwrap();
    let error = run(cmd.env("FAIL", "action"), false);
    assert!(error.contains("combinaut.agents.start"), "{error}");
    assert!(root.join(".orch/setup/journal/complete").exists());
    calls(root);
    fs::remove_file(root.join(".orch/setup/journal/pending-sidebar")).unwrap();
    let order = "agent-order-0c27d383ae79553e";
    for ext in ["json", "lock", "renderer", "start"] {
        fs::write(root.join(format!(".claude/{order}.{ext}")), "{}").unwrap();
    }
    fs::write(root.join(".claude/sidebar.txt"), "shop").unwrap();
    run(cmd.env_remove("FAIL"), true);
    assert!(calls(root).contains("plugin action invoke combinaut.agents.start"));
    let state = root.join(".orch/state/sidebar");
    assert_eq!(
        fs::read_to_string(state.join(format!("{order}.json"))).unwrap(),
        "{}"
    );
    assert_eq!(
        fs::read_to_string(state.join("sidebar.txt")).unwrap(),
        "shop"
    );
    run(&mut cmd, true);
    assert!(!calls(root).contains("plugin action invoke combinaut.agents.start"));
}

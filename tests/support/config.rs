use super::*;

fn setup(root: &Path) -> String {
    let out = command(root, "none").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn retired_settings_and_legacy_warning() {
    let tmp = home();
    let root = tmp.path();
    let config = root.join(".claude/orchestration.toml");
    let env = root.join(".claude/orchestration.env");
    fs::write(&env, "ORCH_PR_AUTHOR=old").unwrap();
    write_retired(&config);
    let out = setup(root);
    assert!(out.contains("orchestration.env is not read") && out.contains("settings.toml wins"));
    assert!(env.is_file());
    assert_eq!(out.matches("dropped ").count(), 1);
    assert!(out.contains("pr.repos audit.git_watch_repos focus.skip_architects (repos and architects come from the open work)"));
    assert!(out.contains("removed pr_tabs.topics"));
    check_retired(&config);
    let second = setup(root);
    assert!(!second.contains("dropped ") && !second.contains("removed pr_tabs.topics"));
    let inline = "pr = { repos = ['acme/web'], author = 'me' }\n[statusline]\nblocks = ['model']\n";
    fs::write(&config, inline).unwrap();
    assert!(setup(root).contains("cannot drop pr.repos in place"));
    assert_eq!(fs::read_to_string(config).unwrap(), inline);
}

#[test]
fn rejects_bad_config_before_cloning() {
    let tmp = home();
    let root = tmp.path();
    let file = root.join("custom.toml");
    let check = |path: &Path, msg: &str| {
        let output = command(root, "none")
            .env("ORCH_CONFIG", path)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && err.contains(msg) && err.contains(path.to_str().unwrap()),
            "{err}"
        );
    };
    check(root, "not a regular file");
    check(&file, "not a regular file");
    assert!(!file.exists());
    fs::write(&file, "guard.big_repo=true").unwrap();
    check(&file, "guard.big_repo is a repo setting");
    assert!(!root.join(".orch").exists());
}

#[test]
fn links_summary_counts_both_scoped_rule_skips() {
    let tmp = home();
    let root = tmp.path();
    setup(root);
    let count = || {
        let out = command(root, "none").arg("--links-only").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout)
            .unwrap()
            .rsplit_once(", ")
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let base = count();
    let rules = root.join(".claude/rules");
    fs::create_dir_all(&rules).unwrap();
    fs::write(rules.join("scoped.md"), "---\npaths: x\n---\nprivate").unwrap();
    assert_eq!(count(), base + 2);
    fs::write(
        root.join(".codex/AGENTS.md"),
        "<!-- orchestration-rules:end -->",
    )
    .unwrap();
    assert_eq!(count(), base + 2);
}

fn check_retired(config: &Path) {
    let text = fs::read_to_string(config).unwrap();
    for s in [
        "Old",
        "repos",
        "skip_architects",
        "Architect names",
        "topics",
    ] {
        assert!(!text.contains(s), "{text}");
    }
    assert!(text.contains("# personal") && text.contains("mine") && text.contains("acme"));
}

fn write_retired(config: &Path) {
    fs::write(
        config,
        r#"# personal
[pr]
author="mine"
repos=[
"acme/web",
]
[audit]
git_watch_repos=[]
[focus]
# Architect names left out of focus reports
skip_architects=["Old"]
[pr_tabs]
org="acme"
topics=[
{name="Old",color="blue"},
]
"#,
    )
    .unwrap();
}

#[test]
fn guard_adapters_share_config_across_installs() {
    let tmp = home();
    let root = tmp.path().canonicalize().unwrap();
    let config = root.join("settings ' shared.toml");
    fs::write(&config, "statusline.blocks=[]\n").unwrap();
    let mut cmd = command(&root, "none");
    cmd.env("ORCH_CONFIG", &config);
    let paths = [
        ".claude/settings.json",
        ".gemini/config/plugins/ai-agent-orchestration/hooks.json",
    ];
    let run = |cmd: &mut Command| {
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout)
                .matches("denies a forbidden command")
                .count(),
            2
        );
        paths.map(|p| fs::read_to_string(root.join(p)).unwrap())
    };
    let first = run(&mut cmd);
    assert_eq!(first, run(&mut cmd));
    check_guard_commands(&first, &config);
}

fn check_guard_commands(first: &[String; 2], config: &Path) {
    let read_doc = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    let claude = read_doc(&first[0]);
    let agy = read_doc(&first[1]);
    for (doc, extra) in [
        (&claude["hooks"], false),
        (&agy["ai-agent-orchestration-guard-bash"], true),
    ] {
        let groups = doc["PreToolUse"].as_array().unwrap();
        assert_eq!(groups.len(), if extra { 1 } else { 2 });
        if !extra {
            assert_eq!(groups[0]["matcher"], "Bash");
        }
        let command = groups[0]["hooks"][0]["command"].as_str().unwrap();
        let mut expected = vec![
            format!("ORCH_CONFIG={}", config.display()),
            env!("CARGO_BIN_EXE_orch").into(),
            "guard".into(),
        ];
        if extra {
            expected.push("--agy".into());
        }
        assert_eq!(shlex::split(command).unwrap(), expected);
    }
}

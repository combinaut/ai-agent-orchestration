//! Usage output contracts.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::SystemTime,
};

fn run(home: &Path, old: bool, args: &[&str], no_color: &str) -> Output {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_orch"));
    if old {
        cmd.arg0("orch-usage");
    } else {
        cmd.arg("usage");
    }
    cmd.env_clear()
        .env("HOME", home)
        .env("TZ", "UTC")
        .env("NO_COLOR", no_color)
        .env("HERDR_SOCKET_PATH", "/tmp/socket")
        .env(
            "PATH",
            std::env::join_paths(
                std::env::split_paths(&std::env::var_os("PATH").unwrap())
                    .filter(|p| !p.ends_with("mise/shims")),
            )
            .unwrap(),
        )
        .args(args)
        .output()
        .unwrap()
}

fn seed(home: &Path) {
    let dir = home.join(".claude/coordinator");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("usage-ledger.tsv"),
        include_bytes!("fixtures/usage/usage-ledger.tsv"),
    )
    .unwrap();
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let cache = include_str!("fixtures/usage/cache.json").replace("NOW", &now.to_string());
    fs::write(dir.join("usage-cache.json"), cache).unwrap();
    let readings = home.join(".claude/context-usage");
    fs::create_dir(&readings).unwrap();
    fs::write(
        readings.join("a.usage"),
        r#"{"seven_day_pct":42.05,"seven_day_resets_at":4102444800}"#,
    )
    .unwrap();
}

#[test]
fn saved_examples() {
    let home = tempfile::tempdir().unwrap();
    seed(home.path());
    let report = run(home.path(), false, &[], "");
    assert!(report.status.success());
    assert_eq!(
        String::from_utf8(report.stdout).unwrap(),
        include_str!("fixtures/usage/report.out")
    );
    fs::write(
        home.path().join(".claude/orchestration.toml"),
        "providers.enabled=['claude','codex','gemini']",
    )
    .unwrap();
    let color = run(home.path(), false, &["--line", "--color"], "");
    assert_eq!(color.stdout, include_bytes!("fixtures/usage/color.out"));
}

fn alias_help(stream: &mut Vec<u8>) {
    let text = std::str::from_utf8(stream).unwrap();
    let help = text.strip_prefix("usage: orch usage ").unwrap();
    *stream = format!("usage: orch-usage {help}").into_bytes();
}

#[test]
fn same_files_and_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    for args in [
        &[][..],
        &["--line"],
        &["--"],
        &["--help"],
        &["--color"],
        &["--bad", "--line"],
    ] {
        let mut expected = run(home, false, args, "");
        match args {
            [] | ["--line"] => (),
            ["--help"] => alias_help(&mut expected.stdout),
            _ => alias_help(&mut expected.stderr),
        }
        assert_eq!(run(home, true, args, ""), expected, "{args:?}");
    }
    assert!(!home.join(".claude").exists());
}

#[test]
fn same_cache_and_ledger() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed(home);
    fs::create_dir_all(home.join(".orch/state/sidebar")).unwrap();
    fs::write(
        home.join(".orch/state/sidebar/agent-order-ed28eb4f3aca4c37.json"),
        r#"{"options":{"icons":"Font"}}"#,
    )
    .unwrap();
    for args in [&[][..], &["--line"], &["--color", "--line", "--icons"]] {
        assert_eq!(
            run(home, false, args, ""),
            run(home, true, args, ""),
            "{args:?}"
        );
    }
    let flags = ["--color", "--line"];
    assert_eq!(run(home, false, &flags, "1"), run(home, true, &flags, "1"));
    let cache = home.join(".claude/coordinator/usage-cache.json");
    fs::write(&cache, "{").unwrap();
    assert_eq!(run(home, false, &flags, ""), run(home, true, &flags, ""));
    assert_eq!(fs::read(cache).unwrap(), b"{");
}

#[test]
fn line_tracks_enabled_providers_with_a_shared_cache() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    seed(home);
    let config = home.join(".claude/orchestration.toml");
    for (names, expected) in [
        ("'claude'", "C 42%"),
        ("'claude','gemini'", "C 42% · G ?"),
        ("'claude','codex','gemini'", "C 42% · X 100%↑ · G ?"),
    ] {
        fs::write(&config, format!("providers.enabled=[{names}]")).unwrap();
        let result = run(home, false, &["--line"], "");
        assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), expected);
    }
}

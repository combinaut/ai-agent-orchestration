use super::{Home, approved_denial, fs, guard};

#[test]
fn large_shell_files() {
    let home = Home::new();
    let file = home.root.join("configure");
    let script = format!("#!/bin/sh\n#{}\ntrue\n", "x".repeat(160_000));
    fs::write(&file, &script).unwrap();
    assert!(guard(&home, &home.root, "./configure").success());
    fs::write(&file, format!("{script}pkill -f vite\n")).unwrap();
    let denied = guard(&home, &home.root, "./configure");
    assert!(denied.stderr_str().contains("Found inside script"));
}

#[test]
fn truncated_utf8_in_non_shell_file() {
    let home = Home::new();
    let file = home.root.join("tool.py");
    let header = "#!/usr/bin/python3\n#";
    fs::write(
        &file,
        format!("{header}{}é\n", "a".repeat(65536 - header.len())),
    )
    .unwrap();
    assert!(guard(&home, &home.root, "./tool.py").success());
    fs::write(&file, b"#!/usr/bin/python3\n\xc3").unwrap();
    approved_denial(&guard(&home, &home.root, "./tool.py"));
}

#[test]
fn github_write_help() {
    let home = Home::new();
    for cmd in [
        "orch github write --help",
        "orch github write -h",
        "github-write --help",
        "github-write -h",
    ] {
        assert!(guard(&home, &home.root, cmd).success(), "{cmd}");
    }
    approved_denial(&guard(&home, &home.root, "github-write --help pr create"));
}

#[test]
fn standalone_advice() {
    let home = Home::new();
    for cmd in [
        "git push origin main",
        "git commit -m 'Generated using Codex'",
    ] {
        let result = guard(&home, &home.root, cmd);
        approved_denial(&result);
        assert!(!result.stderr_str().contains(".ai/"));
    }
}

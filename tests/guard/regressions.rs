use super::{Home, approved_denial, fs, guard};
use std::fmt::Write;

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

#[test]
fn configure_with_many_documents() {
    let home = Home::new();
    let file = home.root.join("configure");
    let mut script = String::from("#!/bin/sh\n");
    for index in 0..429 {
        writeln!(script, "cat <<EOF >> config.log\nchecking {index}\nEOF").unwrap();
    }
    script.push('#');
    script.push_str(&"a".repeat(673_781 - script.len()));
    script.push('\n');
    fs::write(&file, &script).unwrap();
    assert!(guard(&home, &home.root, "./configure").success());
    fs::write(file, format!("{script}kill -9 -1\n")).unwrap();
    assert!(
        guard(&home, &home.root, "./configure")
            .stderr_str()
            .contains("Found inside script")
    );
}

#[test]
fn piped_printf_keeps_its_limit() {
    let home = Home::new();
    for sink in ["tee z.sh", "cat > z.sh"] {
        let command = format!(
            "printf '{}\\n%s -9 -1\\n' kill | {sink}; sh z.sh",
            "a".repeat(66_000)
        );
        approved_denial(&guard(&home, &home.root, &command));
    }
}

#[test]
fn nul_after_shell_prefix() {
    let home = Home::new();
    let file = home.root.join("nulltail.sh");
    fs::write(file, format!("#{}\n\0\nkill -9 -1\n", "a".repeat(66_000))).unwrap();
    approved_denial(&guard(&home, &home.root, "./nulltail.sh"));
}

#[test]
fn shell_prefix_ends_inside_utf8() {
    let home = Home::new();
    let file = home.root.join("x.sh");
    let header = "#!/bin/sh\n#";
    fs::write(
        file,
        format!(
            "{header}{}é\nkill -9 -1\n",
            "a".repeat(65536 - header.len())
        ),
    )
    .unwrap();
    assert!(
        guard(&home, &home.root, "./x.sh")
            .stderr_str()
            .contains("Found inside script")
    );
}

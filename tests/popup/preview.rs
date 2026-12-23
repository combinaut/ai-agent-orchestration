use super::*;

#[test]
fn settings_status_line_probes_style_on_each_visit() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join(".claude");
    std::fs::create_dir(&root).unwrap();
    let (mut master, slave) = terminal();
    let child = launch(home.path(), &slave);
    picture(&mut master, b"\x1b[?2026l");
    for style in ["brief", "detailed"] {
        std::fs::write(
            root.join("settings.json"),
            format!(r#"{{"outputStyle":"{style}"}}"#),
        )
        .unwrap();
        master.write_all(b"\x1b[B\x1b[B\x1b[B\x1b[B").unwrap();
        picture(&mut master, style.as_bytes());
        master.write_all(b"\x1b[A").unwrap();
        picture(&mut master, b"Theme & tab bar");
        master.write_all(b"\x1b[A\x1b[A\x1b[A").unwrap();
        picture(&mut master, b"Coordinator");
    }
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
        Some(0)
    );
}

fn usage_block(home: &Path) -> String {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_orch"))
        .arg("statusline")
        .env_clear()
        .env("HOME", home)
        .env("NO_COLOR", "1")
        .env("ORCH_STATUSLINE_BLOCKS", "usage")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap().trim_end().into()
}

#[test]
fn settings_preview_matches_statusline_usage_with_and_without_font() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".claude/coordinator");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("usage-cache.json"), "{}").unwrap();
    let fonts = home.path().join(if cfg!(target_os = "macos") {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    });
    std::fs::create_dir_all(&fonts).unwrap();
    let escapes = regex::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap();
    for tag in ['C', '\u{102000}'] {
        let usage = usage_block(home.path());
        assert!(usage.starts_with(tag), "{usage:?}");
        let (mut master, slave) = terminal();
        let child = launch_with(home.path(), &slave, &[("NO_COLOR", "1")]);
        picture(&mut master, b"\x1b[?2026l");
        master.write_all(b"\x1b[B\x1b[B\x1b[B\x1b[B").unwrap();
        assert_preview(&mut master, &escapes, &usage);
        master.write_all(b"\x1b").unwrap();
        picture(&mut master, b"\x1b[?1049l");
        assert_eq!(
            child.0.wait_timeout(LIMIT).unwrap().unwrap().code(),
            Some(0)
        );
        std::fs::write(fonts.join("HerdrSidebarIcons-Regular.ttf"), "").unwrap();
    }
}

fn assert_preview(master: &mut File, escapes: &regex::Regex, usage: &str) {
    let screen = picture_all(master, &[b"Preview", b"\x1b[?25l"]);
    let text = escapes.replace_all(&screen, "");
    let preview = text.split_once("Preview").unwrap().1;
    assert!(
        preview
            .split_whitespace()
            .collect::<String>()
            .contains(&usage.split_whitespace().collect::<String>()),
        "{text}"
    );
}

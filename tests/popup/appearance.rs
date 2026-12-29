use super::*;

fn launch_settings(auto: bool) -> (tempfile::TempDir, Popup, File) {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("herdr.toml");
    std::fs::write(&config, format!("[theme]\nname='nord'\nauto_switch={auto}")).unwrap();
    let (master, slave) = terminal();
    let child = launch_with(
        home.path(),
        &slave,
        &[
            ("HERDR_CONFIG_PATH", config.to_str().unwrap()),
            (
                "HERDR_SOCKET_PATH",
                home.path().join("socket").to_str().unwrap(),
            ),
            ("HERDR_ENV", "1"),
        ],
    );
    (home, child, master)
}

fn render(auto: bool, reply: &[u8]) -> String {
    let (_home, _child, mut master) = launch_settings(auto);
    if !reply.is_empty() {
        picture(&mut master, b"\x1b[?996n");
        master.write_all(reply).unwrap();
    }
    picture(&mut master, b"\x1b[?2026l")
}

#[test]
fn light_popup_matches_latte() {
    let frame = render(true, b"\x1b[?997;2n");
    for color in ["239;241;245", "76;79;105", "30;102;245", "204;208;218"] {
        assert!(frame.contains(color), "{color}");
    }
}

#[test]
fn dark_popup_matches_mocha() {
    assert!(render(true, b"\x1b[?997;1n").contains("24;24;37"));
}

#[test]
fn unanswered_popup_uses_terminal_colours() {
    let frame = render(true, b"");
    assert!(frame.contains("\x1b[?996n"));
    assert!(!frame.contains("48;2;"));
}

#[test]
fn fixed_popup_skips_query() {
    let frame = render(false, b"");
    assert!(!frame.contains("\x1b[?996n"));
    assert!(frame.contains("46;52;64"));
}

#[test]
fn keys_around_the_reply_reach_settings() {
    let (_home, _child, mut master) = launch_settings(true);
    picture(&mut master, b"\x1b[?996n");
    master.write_all(b"\x1b[B\x1b[?997;2n\x1b[B").unwrap();
    let mut screen = Screen::ready(&mut master);
    let output = screen.wait_for(&mut master, "▸   Marks & timing");
    assert!(!output.contains("997;2n"));
}

#[test]
fn unanswered_query_accepts_large_paste_and_next_key() {
    let (_home, child, mut master) = launch_settings(true);
    let mut screen = Screen::ready(&mut master);
    master.write_all(b"\x1b[200~").unwrap();
    master.write_all(&vec![b'x'; 4097]).unwrap();
    master.write_all(b"\x1b[201~\x1b[B").unwrap();
    screen.wait_for(&mut master, "▸   Rows");
    assert!(child.0.poll().is_none());
}

#[test]
fn late_reply_does_not_intercept_the_next_key() {
    let (_home, _child, mut master) = launch_settings(true);
    let mut screen = Screen::ready(&mut master);
    master.write_all(b"\x1b[?997;1n\x1b[B").unwrap();
    let output = screen.wait_for(&mut master, "▸   Rows");
    assert!(!output.contains("997;1n"));
}

fn launch_update_demo() -> (tempfile::TempDir, Popup, File) {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("herdr.toml");
    std::fs::write(
        &config,
        "[theme]\nname='gruvbox'\nauto_switch=true\nlight_name='gruvbox-light'\ndark_name='gruvbox'\n",
    )
    .unwrap();
    let (master, slave) = terminal();
    let child = Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "update", "--demo"])
            .env_clear()
            .env("HOME", home.path())
            .env("TERM", "xterm-256color")
            .env("HERDR_CONFIG_PATH", &config)
            .env("HERDR_SOCKET_PATH", home.path().join("socket"))
            .env("HERDR_ENV", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave)
            .start()
            .unwrap(),
    );
    (home, child, master)
}

#[test]
fn theme_switches_while_update_popup_stays_open() {
    let (_home, child, mut master) = launch_update_demo();
    let setup = picture(&mut master, b"\x1b[?996n");
    assert!(setup.contains("\x1b[?2031h"), "{setup:?}");
    master.write_all(b"\x1b[?997;1n").unwrap();
    let dark = picture(&mut master, b"Update now");
    assert!(dark.contains("48;2;40;40;40"), "{dark:?}");
    assert!(dark.contains("215;153;33"), "{dark:?}");
    master.write_all(b"\x1b[?997;2n").unwrap();
    let light = picture(&mut master, b"48;2;251;241;199");
    assert!(light.contains("7;102;120"), "{light:?}");
    master.write_all(b"\x1b[?997;1n").unwrap();
    let back = picture(&mut master, b"48;2;40;40;40");
    assert!(back.contains("215;153;33"), "{back:?}");
    master.write_all(b"\x1b").unwrap();
    let closing = picture(&mut master, b"\x1b[?1049l");
    assert!(closing.contains("\x1b[?2031l"), "{closing:?}");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
}

#[test]
fn theme_switches_while_questions_popup_stays_open() {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("herdr.toml");
    std::fs::write(
        &config,
        "[theme]\nname='gruvbox'\nauto_switch=true\nlight_name='gruvbox-light'\ndark_name='gruvbox'\n",
    )
    .unwrap();
    let question = home.path().join("q.md");
    std::fs::write(&question, "# Question\n\nPick one:\n\n1. Alpha\n2. Beta\n").unwrap();
    let (mut master, slave) = terminal();
    let child = Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "questions", question.to_str().unwrap()])
            .env_clear()
            .env("HOME", home.path())
            .env("TERM", "xterm-256color")
            .env("HERDR_CONFIG_PATH", &config)
            .env("HERDR_SOCKET_PATH", home.path().join("socket"))
            .env("HERDR_ENV", "1")
            .stdin(slave.try_clone().unwrap())
            .stdout(slave)
            .start()
            .unwrap(),
    );
    picture(&mut master, b"\x1b[?996n");
    master.write_all(b"\x1b[?997;1n").unwrap();
    let dark = picture(&mut master, b"\x1b[?2026l");
    assert!(dark.contains("48;2;40;40;40"), "{dark:?}");
    master.write_all(b"\x1b[?997;2n").unwrap();
    let light = picture(&mut master, b"48;2;251;241;199");
    assert!(light.contains("48;2;251;241;199"), "{light:?}");
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert!(child.0.wait_timeout(LIMIT).unwrap().unwrap().success());
}

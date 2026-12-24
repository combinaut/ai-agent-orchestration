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

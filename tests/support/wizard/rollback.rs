use super::*;
use std::{
    io::Write,
    time::{Duration, Instant},
};

const HERDR: &str = r#"#!/bin/sh
case "$*" in
 --version) echo 'herdr 0.9.5';;
 'workspace list'|'plugin unlink '*)
   echo '{"error":{"code":"server_not_running"}}' >&2
   exit 1;;
 'plugin list') cat "$HOME/linked" 2>/dev/null || :;;
 'plugin link '*)
   echo "- combinaut.todo [local:$3]" > "$HOME/linked"
   if ! test -f "$HOME/release"; then
     touch "$HOME/ready"
     while ! test -f "$HOME/release" && test -d "$HOME"; do :; done
   fi;;
esac
"#;

#[test]
fn offline_stop_restores_the_old_link() {
    stop(b"\x1b", true);
}

#[test]
fn offline_stop_prints_cleanup_after_either_key() {
    for key in [b"\x1b", b"\x03"] {
        stop(key, false);
    }
}

fn stop(key: &[u8], old: bool) {
    let tmp = home();
    let root = tmp.path();
    fs::write(root.join("bin/herdr"), HERDR).unwrap();
    fs::write(
        root.join(".claude/orchestration.toml"),
        "providers.enabled=['claude']\n",
    )
    .unwrap();
    let linked = root.join("linked");
    let original = "- combinaut.todo [local:/old/todo-plugin]\n";
    if old {
        fs::write(&linked, original).unwrap();
    }
    let (mut master, slave) = terminal::terminal();
    let child = launch_rollback(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 4]).unwrap();
    screen.wait_for(&mut master, "Plan:");
    master.write_all(b"\r").unwrap();
    screen.wait_for(&mut master, "link-plugin");
    cancel_link(root, &mut master, key);
    let output = terminal::picture(&mut master, b"Setup stopped.");
    assert_eq!(exit(&child).code(), Some(1));
    let notice = "Start Herdr and run: for id in combinaut.todo; do herdr plugin unlink";
    if old {
        assert_eq!(fs::read_to_string(linked).unwrap(), original);
        assert!(!output.contains("plugin unlink"), "{output}");
    } else {
        assert_eq!(output.matches(notice).count(), 1, "{output}");
    }
}

fn cancel_link(root: &Path, master: &mut fs::File, key: &[u8]) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !root.join("ready").exists() {
        assert!(Instant::now() < deadline, "waiting for plugin link");
        std::thread::yield_now();
    }
    assert!(
        fs::read_to_string(root.join("linked"))
            .unwrap()
            .contains("releases")
    );
    master.write_all(key).unwrap();
    fs::write(root.join("release"), "").unwrap();
}

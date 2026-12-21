use super::{
    call, order,
    terminal::{Popup, picture, restored, terminal},
};
use rustix::termios::tcgetattr;
use serde_json::{Value, json};
use std::{fs, io::Write, os::unix::net::UnixListener, path::Path, time::Duration};
use subprocess::Exec;

fn popup(home: &Path, slave: &fs::File) -> Popup {
    Popup(
        Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .args(["popup", "settings"])
            .env_clear()
            .env("HOME", home)
            .env("TERM", "xterm-256color")
            .env("SSH_CONNECTION", "fixture")
            .env("HERDR_SOCKET_PATH", home.join("sock"))
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn snapshot(listener: &UnixListener, arrival: bool) {
    let mut data = json!({
        "workspaces":[{"workspace_id":"a"},{"workspace_id":"b"},{"workspace_id":"one","tokens":{"owner":"a"}}],
        "panes":[{"workspace_id":"a","tokens":{"role":"architect"}},{"workspace_id":"b","tokens":{"role":"architect"}}]
    });
    if arrival {
        data["workspaces"]
            .as_array_mut()
            .unwrap()
            .push(json!({"workspace_id":"c"}));
        data["panes"]
            .as_array_mut()
            .unwrap()
            .push(json!({"workspace_id":"c","tokens":{"role":"architect"}}));
    }
    call(listener, "session.snapshot", &json!({"snapshot":data}));
}

fn check_save(listener: &UnixListener, root: &Path) {
    snapshot(listener, true);
    call(listener, "agent.view.set", &json!({}));
    let moved = call(listener, "workspace.move_block", &json!({}));
    assert_eq!(moved["workspace_ids"], json!(["b", "a", "one", "c"]));
    call(listener, "server.reload_config", &json!({}));
    let saved: Value = serde_json::from_slice(&fs::read(order(root)).unwrap()).unwrap();
    assert_eq!(saved["order"], json!(["b", "a", "c"]));
    assert_eq!(saved["chosen_colors"], json!(["a"]));
    assert_eq!(
        saved["colors"],
        json!({"a":"Violet","b":"Blue","c":"Ochre"})
    );
    assert_eq!(
        saved["options"],
        json!({
            "label":"Tab","icons":"Off","bands":false,"headers":true,"gap":false,"trim":false,
            "marks":false,"animate":false,"hold_done":6,"hold_question":false,"grace":0,
            "fresh":30,"stale":720,"palette":"Herdr","theme":"Light","path":"Full",
            "branch":false,"extras":false
        })
    );
    let config = fs::read_to_string(root.join(".config/herdr/config.toml")).unwrap();
    assert!(config.contains("gruvbox-light"));
    assert!(!config.contains("sidebar_bg"));
}

#[test]
fn settings_sidebar_saves_each_display_option_and_merges_arrivals() {
    let home = tempfile::tempdir_in("/tmp").unwrap();
    let root = home.path();
    let listener = UnixListener::bind(root.join("sock")).unwrap();
    let (mut master, slave) = terminal();
    let before = tcgetattr(&slave).unwrap();
    let child = popup(root, &slave);
    snapshot(&listener, false);
    let first = picture(&mut master, b"\x1b[?2026l");
    assert!(first.contains("1. a  1 worker"));
    press(&mut master, b"c");
    master.write_all(b"r").unwrap();
    snapshot(&listener, false);
    picture(&mut master, b"\x1b[?25l");
    assert!(!order(root).exists());
    change_rows(&mut master);
    master.write_all(b"s").unwrap();
    check_save(&listener, root);
    master.write_all(b"r").unwrap();
    snapshot(&listener, true);
    master.write_all(b"q").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    assert_eq!(
        child
            .0
            .wait_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap()
            .code(),
        Some(0)
    );
    restored(&slave, &before);
}

fn press(master: &mut fs::File, key: &[u8]) {
    master.write_all(key).unwrap();
    picture(master, b"\x1b[?25l");
}

fn change_rows(master: &mut fs::File) {
    press(master, b"c");
    press(master, b"\x1b[1;2B");
    press(master, b"e");
    press(master, b" ");
    for _ in 0..17 {
        press(master, b"\x1b[B");
        press(master, b" ");
    }
}

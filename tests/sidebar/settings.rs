use super::{
    call, order,
    terminal::{Popup, Screen, picture, restored, terminal},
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
        "workspaces":[{"workspace_id":"a"},{"workspace_id":"hidden"},{"workspace_id":"b"},{"workspace_id":"one","tokens":{"owner":"a"}}],
        "agents":[{"workspace_id":"a","name":"Architect::A"},{"workspace_id":"b","name":"Architect::B"}],
        "panes":[{"workspace_id":"hidden","tokens":{"role":"architect"}},{"workspace_id":"a","tokens":{"role":"architect"}},{"workspace_id":"b","tokens":{"role":"architect"}}]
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
    assert_eq!(
        moved["workspace_ids"],
        json!(["b", "hidden", "a", "one", "c"])
    );
    call(listener, "server.reload_config", &json!({}));
    let saved: Value = serde_json::from_slice(&fs::read(order(root)).unwrap()).unwrap();
    assert_eq!(saved["order"], json!(["b", "hidden", "a", "c"]));
    assert_eq!(saved["chosen_colors"], json!(["a"]));
    assert_eq!(
        saved["colors"],
        json!({"a":"Violet","hidden":"Violet","b":"Ochre","c":"Green"})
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
    let mut screen = Screen::ready(&mut master);
    master.write_all(b"\x1b[C").unwrap();
    let focused = screen.frame(&mut master);
    assert!(focused.contains("1. Architect::A  1 worker"), "{focused:?}");
    press(&mut screen, &mut master, b"c");
    press(&mut screen, &mut master, b"\x1b");
    assert!(!order(root).exists());
    change_rows(&mut screen, &mut master);
    press(&mut screen, &mut master, b"s");
    assert!(!order(root).exists());
    stage_status_and_open_models(&mut screen, &mut master);
    fail_settings_write(&mut screen, &mut master, root);
    fail_sidebar_write(&mut screen, &mut master, &listener, root);
    master.write_all(b"a").unwrap();
    check_save(&listener, root);
    screen.wait_for(&mut master, "Saved status line");
    let status = fs::read_to_string(root.join(".orch/settings.toml")).unwrap();
    assert!(status.contains("blocks = [\"context\""));
    master.write_all(b"\x1b").unwrap();
    picture(&mut master, b"\x1b[?1049l");
    let exit = child
        .0
        .wait_timeout(Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(exit.code(), Some(0));
    restored(&slave, &before);
}

fn stage_status_and_open_models(screen: &mut Screen, master: &mut fs::File) {
    next_page(screen, master);
    press(screen, master, b" ");
    press(screen, master, b"\x1b[D");
    press(screen, master, b"\x1b[B");
    press(screen, master, b"\x1b[B");
    press(screen, master, b"\x1b[C");
}

fn fail_sidebar_write(
    screen: &mut Screen,
    master: &mut fs::File,
    listener: &UnixListener,
    root: &Path,
) {
    let target = order(root);
    fs::create_dir(&target).unwrap();
    master.write_all(b"a").unwrap();
    snapshot(listener, true);
    screen.wait_for(master, "expected regular file");
    assert!(target.is_dir());
    assert!(!root.join(".orch/settings.toml").exists());
    fs::remove_dir(target).unwrap();
}

fn fail_settings_write(screen: &mut Screen, master: &mut fs::File, root: &Path) {
    let target = root.join(".orch/settings.toml");
    fs::create_dir(&target).unwrap();
    master.write_all(b"a").unwrap();
    screen.wait_for(master, "settings.toml");
    assert!(!order(root).exists());
    fs::remove_dir(target).unwrap();
}

fn press(screen: &mut Screen, master: &mut fs::File, key: &[u8]) {
    master.write_all(key).unwrap();
    screen.frame(master);
}

fn change_rows(screen: &mut Screen, master: &mut fs::File) {
    press(screen, master, b"c");
    press(screen, master, b"\x1b[B");
    press(screen, master, b"\r");
    press(screen, master, b"\x1b[1;2B");
    for _ in 0..3 {
        press(screen, master, b"\x1b[B");
    }
    press(screen, master, b" ");
    for count in [5, 7, 5] {
        next_page(screen, master);
        change_options(screen, master, count);
    }
}

fn next_page(screen: &mut Screen, master: &mut fs::File) {
    press(screen, master, b"\x1b[D");
    press(screen, master, b"\x1b[B");
    press(screen, master, b"\x1b[C");
}

fn change_options(screen: &mut Screen, master: &mut fs::File, count: usize) {
    for _ in 0..count {
        press(screen, master, b" ");
        press(screen, master, b"\x1b[B");
    }
}

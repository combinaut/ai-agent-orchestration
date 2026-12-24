use super::*;
use std::{io::Write, time::Duration};

#[test]
fn approved_removal_after_sidebar_start() {
    for (kind, verb) in [("local", "unlink"), ("github", "uninstall")] {
        let tmp = home();
        let root = tmp.path();
        let config = root.join(".claude/orchestration.toml");
        fs::write(config, "providers.enabled=['claude']\n").unwrap();
        run(&mut prepare(root, kind, false), true);
        calls(root);
        approve(root);
        let log = calls(root);
        let steps = log
            .lines()
            .filter(|s| {
                s.contains("invoke") || s.contains("hhdebb.herdr-radar") && !s.contains("log list")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            steps,
            [
                "plugin action invoke combinaut.agents.start",
                "plugin action invoke hhdebb.herdr-radar.unconfigure",
                &format!("plugin {verb} hhdebb.herdr-radar"),
                "plugin action invoke combinaut.agents.configure"
            ]
        );
        assert!(root.join("user plugin").is_dir());
    }
}

fn spawn_wizard(root: &Path, slave: &fs::File) -> terminal::Popup {
    terminal::Popup(
        subprocess::Exec::cmd(env!("CARGO_BIN_EXE_orch"))
            .arg("setup")
            .env_clear()
            .env("HOME", root)
            .env("TERM", "xterm-256color")
            .env("ORCH_REPO_URL", root.join("source"))
            .env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .start()
            .unwrap(),
    )
}

fn approve(root: &Path) {
    let (mut master, slave) = terminal::terminal();
    let child = spawn_wizard(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 7]).unwrap();
    screen.wait_for(&mut master, "Coordinator.");
    master.write_all(b"\x1b").unwrap();
    let output = screen.wait_for(&mut master, "Remove Radar now?");
    assert_eq!(output.matches("Remove Radar now?").count(), 1);
    master.write_all(b"Yes\n").unwrap();
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap()
            .success()
    );
}

#[test]
fn escape_on_verify_still_asks_to_remove_radar() {
    let tmp = home();
    let root = tmp.path();
    fs::write(
        root.join(".claude/orchestration.toml"),
        "providers.enabled=['claude']\n",
    )
    .unwrap();
    run(&mut prepare(root, "local", false), true);
    file(&root.join("bin/gh"), "#!/bin/sh\n/bin/sleep 5\n");
    let (mut master, slave) = terminal::terminal();
    let child = spawn_wizard(root, &slave);
    let mut screen = terminal::Screen::ready(&mut master);
    master.write_all(&[b'\r'; 7]).unwrap();
    screen.wait_for(&mut master, "Checking");
    master.write_all(b"\x1b").unwrap();
    let output = screen.wait_for(&mut master, "Remove Radar now?");
    assert!(output.contains("Remove Radar now?"), "{output}");
    master.write_all(b"No\n").unwrap();
    assert!(
        child
            .0
            .wait_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap()
            .success()
    );
}

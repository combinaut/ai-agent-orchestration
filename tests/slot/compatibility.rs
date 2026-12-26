use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::sandbox::{HOLD, NO_PROCESS, Sandbox, Tool};
use super::signals::PAIR;
use super::support::output;

#[test]
fn both_tools_stop_a_job() {
    for (holder, tool) in [
        (Tool::New, Tool::New),
        (Tool::New, Tool::Alias),
        (Tool::Alias, Tool::New),
    ] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(holder, PAIR);
        sandbox.wait_for_identity(taker.job.unwrap());
        let stop = sandbox.run(tool, &["stop", "a-job"]);
        assert!(stop.status.success(), "{tool:?}: {stop:?}");
        let steps = String::from_utf8(stop.stdout).unwrap();
        assert!(steps.contains("sent TERM to pid "), "{steps}");
        assert!(steps.ends_with("stopped; slot removed\n"), "{steps}");
        assert_eq!(taker.finish(), 143);
    }
}

#[test]
fn both_tools_list_the_same_slot() {
    for holder in [Tool::New, Tool::Alias] {
        let sandbox = Sandbox::new();
        let taker = sandbox.start(holder, HOLD);
        sandbox.check_list(Tool::New);
        sandbox.check_list(Tool::Alias);
        assert_eq!(taker.finish(), 0);
    }
}

#[test]
fn alias_scans_ignore_the_kernel_lock() {
    let s = Sandbox::new();
    fs::create_dir_all(s.slot_file("")).unwrap();
    let path = s.slot_file(".lock.rust");
    for pid in [std::process::id().to_string(), NO_PROCESS.to_owned()] {
        fs::write(&path, &pid).unwrap();
        assert_eq!(s.run(Tool::Alias, &["count"]).stdout, b"0\n");
        assert_eq!(s.run(Tool::Alias, &["list"]).stdout, b"");
        assert!(s.run(Tool::Alias, &["prune"]).status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), pid);
    }
}

#[test]
fn exported_cap_keeps_the_configured_folder_for_both_tools() {
    let s = Sandbox::new();
    fs::create_dir_all(s.slot_file("")).unwrap();
    fs::write(s.slot_file("a-job"), std::process::id().to_string()).unwrap();
    let config = s.0.path().join("settings.toml");
    fs::write(
        &config,
        format!("[heavy_slots]\ndir = '{}'\n", s.slot_file("").display()),
    )
    .unwrap();
    for tool in [Tool::Alias, Tool::New] {
        let result = output(
            s.command(tool)
                .env_remove("ORCH_HEAVY_SLOTS_DIR")
                .env("ORCH_CONFIG", &config)
                .arg("count"),
        );
        assert_eq!(result.stdout, b"1\n", "{tool:?}: {result:?}");
    }
}

#[test]
fn both_tools_ignore_unreadable_slots_when_scanning() {
    let sandbox = Sandbox::new();
    fs::create_dir_all(sandbox.slot_file("")).unwrap();
    let unreadable = sandbox.slot_file("b-unreadable");
    fs::write(&unreadable, std::process::id().to_string()).unwrap();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(
        fs::read(&unreadable).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied
    );

    for tool in [Tool::Alias, Tool::New] {
        assert_eq!(sandbox.run(tool, &["list"]).stdout, b"");
        assert_eq!(sandbox.run(tool, &["count"]).stdout, b"0\n");
        assert!(sandbox.run(tool, &["prune"]).status.success());
        assert!(unreadable.is_file());

        let taken = output(
            sandbox
                .command(tool)
                .env("ORCH_HEAVY_SLOTS_MAX", "1")
                .args(["take", "a-other", "--wait-max", "0", "--", "echo", "ran"]),
        );
        assert!(taken.status.success(), "{tool:?}: {taken:?}");
        assert_eq!(taken.stdout, b"ran\n");
        check_unreadable_name(&sandbox, tool);
    }
}

fn check_unreadable_name(sandbox: &Sandbox, tool: Tool) {
    let take = sandbox.run(
        tool,
        &["take", "b-unreadable", "--wait-max", "0", "--", "true"],
    );
    assert_eq!(take.status.code(), Some(65), "{tool:?}: {take:?}");
    let stop = sandbox.run(tool, &["stop", "b-unreadable"]);
    assert_eq!(stop.status.code(), Some(65), "{tool:?}: {stop:?}");
    assert!(String::from_utf8_lossy(&stop.stderr).contains("pid missing is not running"));
}

#[test]
fn orch_home_controls_admission() {
    let s = Sandbox::new();
    let root = s.0.path().join("orch");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(s.slot_file("")).unwrap();
    fs::write(s.slot_file("a-held"), std::process::id().to_string()).unwrap();
    fs::write(
        root.join("settings.toml"),
        "[heavy_slots]\nmax=1\ndir='~/slots'",
    )
    .unwrap();
    let result = output(
        s.command(Tool::New)
            .env("ORCH_HOME", root)
            .env_remove("ORCH_HEAVY_SLOTS_DIR")
            .env_remove("ORCH_HEAVY_SLOTS_MAX")
            .args(["take", "a-second", "--wait-max", "1", "--", "true"]),
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("NEED SLOT"),
        "{result:?}"
    );
    assert_eq!(result.stdout, b"");
    assert_eq!(
        String::from_utf8_lossy(&result.stderr)
            .matches("waiting for a slot")
            .count(),
        1
    );
}

#[test]
fn default_slot_directory_tracks_data_move() {
    for folder in [".claude/heavy-slots", ".orch/state/slots"] {
        let s = Sandbox::new();
        let dir = s.0.path().join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a-held"), std::process::id().to_string()).unwrap();
        let result = output(
            s.command(Tool::New)
                .env_remove("ORCH_HEAVY_SLOTS_DIR")
                .env_remove("CLAUDE_CONFIG_DIR")
                .arg("count"),
        );
        assert_eq!(result.stdout, b"1\n", "{folder}: {result:?}");
    }
}

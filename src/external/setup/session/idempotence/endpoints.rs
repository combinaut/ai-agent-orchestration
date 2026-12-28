use super::{Command, Event, Path, Session, env, fs, interrupt, plan, run_isolated, seed};
use crate::domain::setup::Action;
use std::os::unix::{fs::MetadataExt, net::UnixListener};

fn pipe(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

#[test]
fn moves_pipes_and_sockets_without_backing_them_up() {
    let key = "ORCH_TEST_REPORT_ENDPOINTS";
    if env::var_os(key).is_none() {
        return run_isolated("moves_pipes_and_sockets_without_backing_them_up", key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    seed(&home);
    let old = home.join(".claude/worker-reports");
    let new = home.join(".orch/reports");
    let entries = ["agent/gate", "agent/events"];
    pipe(&old.join(entries[0]));
    let _listener = UnixListener::bind("home/.claude/worker-reports/agent/events").unwrap();
    let inodes = |root: &Path| entries.map(|name| root.join(name).metadata().unwrap().ino());
    let original = inodes(&old);
    let session = Session::open(false, Some("herdr".into())).unwrap();
    let step = plan(&session.facts)
        .iter()
        .position(|a| matches!(a, Action::Relocate(p, _) if p == &old))
        .unwrap();
    interrupt(&session, step);
    assert!(!old.is_symlink() && !new.exists());
    assert_eq!(inodes(&old), original);
    install_with_notice(&session);
    assert_eq!(inodes(&new), original);
    let backup = session.backup.join("worker-reports");
    assert!(backup.join("agent/task").is_file());
    assert!(entries.iter().all(|name| !backup.join(name).exists()));
}

fn install_with_notice(session: &Session) {
    let mut notices = 0;
    session
        .apply_changes(
            &session.config,
            &mut |_, _, event| {
                if matches!(
                    event,
                    Event::Notice("Backup skipped named pipes and sockets.")
                ) {
                    notices += 1;
                }
                Ok(())
            },
            false,
        )
        .unwrap();
    assert_eq!(notices, 1);
}

#[test]
fn skips_endpoints_in_runtime_state() {
    let key = "ORCH_TEST_RUNTIME_ENDPOINTS";
    if env::var_os(key).is_none() {
        return run_isolated("skips_endpoints_in_runtime_state", key, "1");
    }
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    let old = home.join(".claude");
    pipe(&old.join("heavy-slots/.lock/pid"));
    pipe(&old.join("coordinator/watchers/prod-context/coordinator-feed.monitor"));
    pipe(&old.join("coordinator/v2/bindings/held.json"));
    let session = Session::open(false, Some("herdr".into())).unwrap();
    super::install(&session);
    assert!(!home.join(".orch/state/bindings/held.json").exists());
}

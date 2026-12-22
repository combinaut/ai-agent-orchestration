use super::{Command, Event, ExitStatusExt, Session, env, fs, install, run_isolated};
use crate::{domain::setup::Action, external::setup::uninstall::Plan};
use rustix::process::{Signal, getpid, kill_process};

fn crash() {
    let session = Session::open(false, Some("herdr".into())).unwrap();
    session
        .apply(&session.config, |_, action, event| {
            if matches!(event, Event::Done) && matches!(action, Action::Plugin(_)) {
                kill_process(getpid(), Signal::KILL).unwrap();
            }
            Ok(())
        })
        .unwrap();
    panic!("plugin not installed");
}

#[test]
fn interrupted_install_remains_uninstallable() {
    let test = "interrupted_install_remains_uninstallable";
    let key = "ORCH_TEST_CRASH";
    match env::var(key).as_deref() {
        Ok("kill") => return crash(),
        Ok("recover") => (),
        _ => return run_isolated(test, key, "recover"),
    }
    let home = env::current_dir().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .arg(test)
        .env(key, "kill")
        .status()
        .unwrap();
    assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
    assert!(home.join(".claude/settings.json").exists());
    install(&Session::open(false, Some("herdr".into())).unwrap());
    Plan::load().unwrap().unwrap().remove(false).unwrap();
    assert!(!home.join(".claude/settings.json").exists());
    assert!(!home.join(".local/bin/orch-signal").is_symlink());
    assert!(!home.join("plugins").exists());
}

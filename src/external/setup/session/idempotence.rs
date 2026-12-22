use super::{Error, Event, Path, Session, fs, plan};
use std::{env, os::unix::process::ExitStatusExt, process::Command};
#[path = "../../../../tests/support/setup_fixture.rs"]
mod setup_fixture;
#[path = "../../../../tests/support/setup_tree.rs"]
mod setup_tree;
use setup_tree::Tree;

#[path = "../../../../tests/support/setup_sandbox.rs"]
mod setup_sandbox;

const SHARDS: usize = 3;

#[test]
fn every_action_resumes_to_the_clean_install() {
    if let Ok(shard) = env::var("ORCH_TEST_INSTALL_SHARD") {
        exercise(shard.parse().unwrap());
        return;
    }
    std::thread::scope(|scope| {
        for shard in 0..SHARDS {
            scope.spawn(move || run_shard(shard));
        }
    });
}

fn run_shard(shard: usize) {
    run_isolated(
        "every_action_resumes_to_the_clean_install",
        "ORCH_TEST_INSTALL_SHARD",
        &shard.to_string(),
    );
}

fn run_isolated(test: &str, key: &str, value: &str) {
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    setup_sandbox::tools(&root);
    let output = setup_sandbox::isolated(&root, &env::current_exe().unwrap())
        .arg(format!("session::idempotence::{test}"))
        .arg("--nocapture")
        .env(key, value)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join("home/.orch/setup/journal/complete").is_file());
}

fn install(session: &Session) {
    session
        .apply_changes(&session.config, &mut |_, _, _| Ok(()))
        .unwrap();
}

#[test]
fn stale_locks_are_reclaimed_after_sigkill() {
    match env::var("ORCH_TEST_REPAIR").as_deref() {
        Ok("kill") => kill_during_repair(),
        Ok("recover") => {
            let home = env::current_dir().unwrap().join("home");
            assert_eq!(env::var_os("HOME").unwrap(), home);
            fs::create_dir(&home).unwrap();
            install(&Session::open(false, Some("herdr".into())).unwrap());
            recover_locks(&home, &Tree::capture(&home, false, &[]));
        }
        _ => run_isolated(
            "stale_locks_are_reclaimed_after_sigkill",
            "ORCH_TEST_REPAIR",
            "recover",
        ),
    }
}

fn kill_during_repair() {
    use rustix::process::{Signal, getpid, kill_process};
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    let session = Session::open(false, Some("herdr".into())).unwrap();
    session
        .apply(&session.config, |_, _, event| {
            if matches!(event, Event::Done) {
                kill_process(getpid(), Signal::KILL).unwrap();
            }
            Ok(())
        })
        .unwrap();
    panic!("repair did not reach a completed action");
}

fn recover_locks(home: &Path, clean: &Tree) {
    fs::remove_file(home.join(".local/bin/orch-signal")).unwrap();
    let mut child = Command::new(env::current_exe().unwrap())
        .arg("session::idempotence::stale_locks_are_reclaimed_after_sigkill")
        .env("ORCH_TEST_REPAIR", "kill")
        .spawn()
        .unwrap();
    let owner = child.id().to_string();
    assert_eq!(
        child.wait().unwrap().signal(),
        Some(rustix::process::Signal::KILL.as_raw())
    );
    for lock in [".claude/.orch-install.lock", ".orch/setup/install.lock"] {
        assert_eq!(fs::read_link(home.join(lock)).unwrap(), Path::new(&owner));
    }
    let rerun = Session::open(false, Some("herdr".into())).unwrap();
    assert_eq!(plan(&rerun.facts), vec![]);
    install(&rerun);
    clean.compare(&Tree::capture(home, false, &[]));
}

fn exercise(shard: usize) {
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    fs::create_dir(&home).unwrap();
    let first = Session::open(false, Some("herdr".into())).unwrap();
    install(&first);
    let clean = Tree::capture(&home, false, &[]);
    let actions = plan(&first.facts);
    assert!(shard < SHARDS && actions.len() >= SHARDS);
    for (step, action) in actions.iter().enumerate().skip(shard).step_by(SHARDS) {
        eprintln!("Interrupt after {step} {action}");
        reset(&first, &home);
        interrupt(&first, step);
        let rerun = Session::open(false, Some("herdr".into())).unwrap();
        install(&rerun);
        clean.compare(&Tree::capture(&home, false, &[]));
    }
}

fn reset(first: &Session, home: &Path) {
    let staged = first.checkout.as_ref().unwrap().path();
    fs::rename(&first.facts.layout.repo, staged).unwrap();
    let previous = tempfile::tempdir().unwrap();
    fs::rename(home, previous.path().join("installed")).unwrap();
    fs::create_dir(home).unwrap();
}

fn interrupt(first: &Session, step: usize) {
    let result = first.apply(&first.config, |index, _, event| {
        if index == step && matches!(event, Event::Done) {
            return Err(Error::Io(std::io::ErrorKind::Interrupted.into()));
        }
        Ok(())
    });
    assert!(matches!(result, Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::Interrupted));
}

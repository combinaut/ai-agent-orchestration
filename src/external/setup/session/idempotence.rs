use super::{Error, Event, Path, Session, fs, plan};
use std::{env, os::unix::fs::PermissionsExt, process::Command};
#[path = "../../../../tests/support/setup_fixture.rs"]
mod setup_fixture;
#[path = "../../../../tests/support/setup_tree.rs"]
mod setup_tree;
use setup_tree::Tree;

const HERDR: &str = r#"#!/bin/sh
case "$*" in
 --version) echo "herdr 0.9.5";;
 'workspace list') echo server_not_running >&2; exit 1;;
 'plugin list') cat "$HOME/plugins" 2>/dev/null || :;;
 'plugin link '*)
   name=${3##*/}
   echo "- combinaut.${name%-plugin} [local:$3]" >> "$HOME/plugins";;
esac
"#;

fn tools(root: &Path) {
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    for tool in ["gh", "launchctl", "systemctl", "herdr"] {
        let path = bin.join(tool);
        fs::write(
            &path,
            if tool == "herdr" {
                HERDR
            } else {
                "#!/bin/sh\nexit 1\n"
            },
        )
        .unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    setup_fixture::create(root);
}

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
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    tools(&root);
    let output = Command::new(env::current_exe().unwrap())
        .args([
            "session::idempotence::every_action_resumes_to_the_clean_install",
            "--nocapture",
        ])
        .env_clear()
        .current_dir(&root)
        .env("ORCH_TEST_INSTALL_SHARD", shard.to_string())
        .env("HOME", root.join("home"))
        .env("TMPDIR", &root)
        .env("ORCH_REPO_URL", setup_fixture::origin(&root))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .env(
            "PATH",
            format!(
                "{}/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin",
                root.display()
            ),
        )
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

fn repeat(home: &Path) {
    let before = Tree::capture(home, true);
    for _ in 2..=3 {
        let session = Session::open(false, Some("herdr".into())).unwrap();
        assert_eq!(plan(&session.facts), vec![]);
        install(&session);
        before.compare(&Tree::capture(home, true));
    }
}

fn exercise(shard: usize) {
    let home = env::current_dir().unwrap().join("home");
    assert_eq!(env::var_os("HOME").unwrap(), home);
    fs::create_dir(&home).unwrap();
    let first = Session::open(false, Some("herdr".into())).unwrap();
    install(&first);
    let clean = Tree::capture(&home, false);
    if shard == 0 {
        repeat(&home);
    }
    let actions = plan(&first.facts);
    assert!(shard < SHARDS && actions.len() >= SHARDS);
    for (step, action) in actions.iter().enumerate().skip(shard).step_by(SHARDS) {
        eprintln!("Interrupt after {step} {action}");
        reset(&first, &home);
        interrupt(&first, step);
        let rerun = Session::open(false, Some("herdr".into())).unwrap();
        install(&rerun);
        clean.compare(&Tree::capture(&home, false));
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

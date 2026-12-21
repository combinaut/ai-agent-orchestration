use super::{Command, Path, fs};
use std::path::PathBuf;

#[derive(Clone, Copy)]
pub(super) enum Payload {
    Runtime,
    ShellUpgrade,
}

pub(super) fn origin(home: &Path) -> PathBuf {
    home.join("bin/setup-origin.git")
}

pub(super) fn create(home: &Path, payload: Payload) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = origin(home);
    let tree = git(home, source, &["rev-parse", "HEAD^{tree}"]);
    init(home, source, &fixture);
    git(home, &fixture, &["read-tree", &tree]);
    trim(home, &fixture, payload);
    let tree = git(home, &fixture, &["write-tree"]);
    let revision = git(
        home,
        &fixture,
        &["commit-tree", &tree, "-m", "test: seed setup fixture"],
    );
    git(
        home,
        &fixture,
        &["update-ref", "refs/heads/main", &revision],
    );
}

fn init(home: &Path, source: &Path, fixture: &Path) {
    let objects = git(
        home,
        source,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ],
    );
    fs::create_dir(fixture).unwrap();
    git(home, fixture, &["init", "--bare", "--initial-branch=main"]);
    fs::write(
        fixture.join("objects/info/alternates"),
        format!("{objects}\n"),
    )
    .unwrap();
}

fn trim(home: &Path, fixture: &Path, payload: Payload) {
    let mut args = vec![
        "rm",
        "-rq",
        "--cached",
        "--ignore-unmatch",
        "--",
        "src",
        "tests",
        ".github",
    ];
    if matches!(payload, Payload::ShellUpgrade) {
        args.extend([
            "skills",
            "coordinator/watchers",
            ":(exclude)skills/architect/SKILL.md",
            ":(exclude)coordinator/watchers/coord-lib.sh",
            ":(exclude)coordinator/watchers/bind-self.py",
            ":(exclude)coordinator/watchers/feed-monitor.sh",
        ]);
    }
    git(home, fixture, &args);
}

fn git(home: &Path, dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Setup Fixture",
            "-c",
            "user.email=setup@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

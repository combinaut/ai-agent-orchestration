//! Full setup with isolated tool adapters.
use std::{fs, path::Path, process::Command};

#[path = "support/setup_fixture.rs"]
mod setup_fixture;
#[path = "support/setup_sandbox.rs"]
mod setup_sandbox;
#[path = "support/setup_tree.rs"]
mod setup_tree;

fn setup(root: &Path, args: &[&str]) -> String {
    let output = setup_sandbox::isolated(root, Path::new(env!("CARGO_BIN_EXE_orch")))
        .arg("setup")
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn repeated_setup_leaves_the_install_untouched() {
    let temp = setup_fixture::Home::new();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    setup_sandbox::tools(&root);
    setup(&root, &["--env", "herdr"]);
    let before = setup_tree::Tree::capture(&home, true, &[]);
    for _ in 2..=3 {
        assert_eq!(
            setup(&root, &["plan"]),
            "Background watchers were not registered because the home folder is not the account's own.\n"
        );
        setup(&root, &["--env", "herdr"]);
        before.compare(&setup_tree::Tree::capture(&home, true, &[]));
    }
}

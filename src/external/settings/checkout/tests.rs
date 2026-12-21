use super::{LOCAL, layers};
use crate::domain::settings::{Values, resolve};
use std::{fs, path::Path, process::Command};

fn git(root: &Path, args: &[&str]) {
    let result = Command::new("git")
        .current_dir(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn main_and_linked_local_settings() {
    let temp = tempfile::tempdir().unwrap();
    let main = temp.path();
    git(main, &["init", "-b", "main"]);
    git(main, &["worktree", "add", "--orphan", "linked"]);
    let linked = main.join("linked");
    fs::write(
        linked.join(".orchestration.toml"),
        "guard.big_repo=false\nreview.finalize_comment=false\npi.deepseek=true",
    )
    .unwrap();
    fs::write(
        main.join(LOCAL),
        "guard.big_repo=true\nfocus.architect='main'",
    )
    .unwrap();
    fs::write(
        linked.join(LOCAL),
        "focus.architect='linked'\npi.deepseek=true",
    )
    .unwrap();
    check_layers(&linked);
}

fn check_layers(linked: &Path) {
    let mut warnings = vec![];
    let files = layers(&linked.join(LOCAL), "", &mut warnings).unwrap();
    let env = Values::from([("ORCH_REVIEW_FINALIZE_COMMENT", "1".into())]);
    let values = resolve("", &env, &files, true, &mut warnings);
    assert_eq!(values["ORCH_BIG_REPO"], "1");
    assert_eq!(values["ORCH_FOCUS_ARCHITECT"], "linked");
    assert_eq!(values["ORCH_REVIEW_FINALIZE_COMMENT"], "1");
    assert_eq!(values["ORCH_PI_DEEPSEEK"], "1");
    assert_eq!(warnings.len(), 1);
    git(linked, &["add", "-f", LOCAL]);
    let tracked = layers(linked, "", &mut warnings).unwrap();
    assert_eq!(
        resolve("", &env, &tracked, true, &mut warnings)["ORCH_PI_DEEPSEEK"],
        "0"
    );
    assert!(warnings.iter().any(|w| w.contains("is tracked by git")));
}

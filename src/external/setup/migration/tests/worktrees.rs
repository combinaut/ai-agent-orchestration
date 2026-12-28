use super::*;
fn values(dir: &Path) -> crate::domain::settings::Values {
    let files = crate::external::settings::layers(dir).unwrap();
    crate::domain::settings::resolved_repo(
        files,
        &crate::domain::settings::Values::new(),
        &mut vec![],
    )
}
#[test]
fn linked_layers() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path();
    let dir = clone_repo(home);
    seed(&dir, home);
    git(
        &dir,
        &["worktree", "add", "-q", "-b", "before", "../before"],
    )
    .unwrap();
    apply(&convert(home, OLD));
    git(&dir, &["worktree", "add", "-q", "-b", "after", "../after"]).unwrap();
    for name in ["before", "after"] {
        let current = values(&home.join(name));
        assert_eq!(current["ORCH_BIG_REPO"], "1");
        assert_eq!(current["ORCH_FOCUS_PATTERN"], "billing");
    }
    let after = home.join("after");
    fs::write(after.join(LOCAL), "focus.pattern='mine'").unwrap();
    let local = values(&after);
    assert_eq!(local["ORCH_BIG_REPO"], "1");
    assert_eq!(local["ORCH_FOCUS_PATTERN"], "mine");
    fs::write(after.join(LOCAL), "guard.big_repo=false").unwrap();
    assert_eq!(values(&after)["ORCH_BIG_REPO"], "0");
}
#[test]
fn concurrent_personal_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = clone_repo(tmp.path());
    let f = convert(tmp.path(), OLD);
    let path = dir.join(LOCAL);
    fs::write(&path, "focus.pattern='mine'").unwrap();
    let action = Action::Write(path.clone());
    let mut writer = Writer::new(&f, &[], "").unwrap();
    assert!(writer.execute(&action).is_err());
    assert_eq!(read(&path).unwrap(), "focus.pattern='mine'");
}
fn seed(dir: &Path, home: &Path) {
    let out = child::run("git", |c| {
        c.env_clear()
            .env("HOME", home)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ])
    })
    .unwrap();
    assert!(out.status.success(), "{out:?}");
}

use super::{Command, Path, Value, doctor, fake, fs};

#[test]
fn disabled_watcher_services_report_ok() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let check = Command::new(env!("CARGO_BIN_EXE_orch"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
        .env("ORCH_WATCHERS_SERVICE", "0")
        .args(["doctor", "--check", "watchers"])
        .output()
        .unwrap();
    assert!(check.status.success(), "{check:?}");
    let out = String::from_utf8_lossy(&check.stdout);
    assert!(out.contains("disabled"), "{out}");

    let full = doctor(home)
        .env("ORCH_WATCHERS_SERVICE", "0")
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&full.stdout).unwrap();
    assert_eq!(data["checks"]["Watchers"]["ok"], true, "{data}");
}

#[test]
fn install_check_uses_orch_install_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let custom = home.join("custom-clone");
    fs::create_dir_all(custom.join(".git")).unwrap();
    fake(
        home,
        "git",
        r#"case "$*" in
 *"rev-parse --absolute-git-dir"*) echo "$ORCH_INSTALL_DIR/.git";;
 *"rev-parse --abbrev-ref HEAD"*) echo "${BRANCH:-main}";;
 *"status --porcelain"*) echo "$DIRTY";;
 *"fetch --quiet"*) ;;
 *"rev-parse HEAD @{u}"*) printf 'aaa\naaa\n';;
 *) exit 0;;
esac"#,
    );
    let install = |branch: &str, dirty: &str| {
        let out = doctor(home)
            .env("ORCH_INSTALL_DIR", &custom)
            .env("BRANCH", branch)
            .env("DIRTY", dirty)
            .output()
            .unwrap();
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        data["checks"]["Install"].clone()
    };
    assert_eq!(install("main", "")["ok"], true);
    for (branch, dirty, expected) in [
        ("main", " M skills/a.md", "skills/a.md"),
        ("heads/trial-340", "", "install line"),
    ] {
        let check = install(branch, dirty);
        assert!(check["message"].as_str().unwrap().contains(expected));
    }
}

fn seed_direct_install(home: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    let exe = home.join(".local/bin/orch");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    let status = Command::new("/bin/cp")
        .args([Path::new(env!("CARGO_BIN_EXE_orch")), &exe])
        .status()
        .unwrap();
    assert!(status.success());
    let clone = home.join(".orch/releases").join(env!("CARGO_PKG_VERSION"));
    fs::create_dir_all(clone.join(".git")).unwrap();
    fake(
        home,
        "git",
        r#"case "$*" in
 *"rev-parse --absolute-git-dir"*) echo "$CLONE/.git";;
 *"rev-parse --abbrev-ref HEAD"*) echo "${BRANCH:-main}";;
 *"status --porcelain"*) ;;
 *"fetch --quiet"*) ;;
 *"rev-parse HEAD @{u}"*) printf '%s\n%s\n' "$HEAD_REF" "$TIP_REF";;
 *"rev-list --count"*) echo 0;;
 *"log "*) echo "$TIP_REF";;
 *) exit 0;;
esac"#,
    );
    fake(home, "curl", r#"printf '{"tag_name":"%s"}' "$RELEASE_TAG""#);
    (exe, clone)
}

fn check_install(exe: &Path, home: &Path, clone: &Path, refs: (&str, &str), tag: &str) -> Value {
    let out = Command::new(exe)
        .env_clear()
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
        .env("CLONE", clone)
        .env("HEAD_REF", refs.0)
        .env("TIP_REF", refs.1)
        .env("RELEASE_TAG", tag)
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    data["checks"]["Install"].clone()
}

#[test]
fn pending_setup_is_not_a_version_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (exe, clone) = seed_direct_install(home);
    let state = home.join(".orch/state");
    fs::create_dir_all(&state).unwrap();
    let tag = concat!("v", env!("CARGO_PKG_VERSION"));
    fs::write(state.join("update.refresh"), tag).unwrap();
    let check = check_install(&exe, home, &clone, ("aaa", "aaa"), tag);
    let message = check["message"].as_str().unwrap();
    assert!(
        message.contains("Setup is not finished") && !message.contains("→"),
        "{message}"
    );
}

#[test]
fn install_uses_updater_for_releases_and_reports_clone_drift_separately() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let (exe, clone) = seed_direct_install(home);

    let unreleased = check_install(
        &exe,
        home,
        &clone,
        ("aaa", "bbb"),
        concat!("v", env!("CARGO_PKG_VERSION")),
    );
    assert_eq!(unreleased["ok"], true, "{unreleased}");
    let msg = unreleased["message"].as_str().unwrap();
    assert!(!msg.contains("Open the Update tab"), "{msg}");
    assert!(msg.contains("unreleased"), "{msg}");

    let released = check_install(&exe, home, &clone, ("aaa", "aaa"), "v99.0.0");
    assert_eq!(released["ok"], false, "{released}");
    let msg = released["message"].as_str().unwrap();
    assert!(
        msg.contains("v99.0.0") && msg.contains("Open the Update tab"),
        "{msg}"
    );
}

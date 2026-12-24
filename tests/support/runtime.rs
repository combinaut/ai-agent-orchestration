use super::*;

pub(super) fn file(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}
pub(super) fn setup(root: &Path) -> Command {
    let mut cmd = command(root, "none");
    cmd.env("ORCH_REPO_URL", root.join("source"));
    cmd.env("PATH", format!("{}/bin:/usr/bin:/bin", root.display()))
        .env_remove("ORCH_ENV");
    cmd
}
pub(super) fn fixture(root: &Path) {
    source(root);
    fs::remove_file(root.join("bin/herdr")).unwrap();
    file(&root.join("bin/jq"), "#!/bin/sh\nexit 0\n");
    file(
        &root.join("bin/curl"),
        r#"#!/bin/sh
test "$2" = https://herdr.dev/install.sh || exit 1
echo "$2" >> "$HOME/downloads"
case "$CASE" in
  empty) : > "$4"; exit 0;;
  fail) echo 'touch "$HOME/executed"' > "$4"; exit 1;;
esac
cat > "$4" <<'INSTALL'
#!/bin/sh
test "$CASE" != slow || sleep 11
cp "$HOME/candidate" "$HERDR_INSTALL_DIR/herdr"
INSTALL
"#,
    );
}

fn candidate(root: &Path, version: &str) {
    file(
        &root.join("candidate"),
        &format!(
            r#"#!/bin/sh
echo "$*" >> "$HOME/calls"
case "$*" in
  --version) echo "herdr {version}";;
  'workspace list') echo server_not_running >&2; exit 1;;
esac
"#
        ),
    );
}
pub(super) fn run(cmd: &mut Command, ok: bool) -> String {
    let output = cmd.output().unwrap();
    assert_eq!(output.status.success(), ok, "{output:?}");
    format!(
        "{}{}",
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap()
    )
}

#[test]
fn managed_install_upgrade_and_reuse() {
    let tmp = home();
    let root = tmp.path();
    fixture(root);
    candidate(root, "0.9.5");
    let managed = root.join(".local/bin/herdr");
    let mut cmd = setup(root);
    let first = run(&mut cmd, true);
    assert!(first.contains("Herdr installed (0.9.5)"), "{first}");
    assert!(managed.is_file() && managed.metadata().unwrap().permissions().mode() & 0o111 != 0);
    assert!(!root.join(".claude/herdr-radar").exists());
    assert!(first.contains("Herdr Sidebar Icons"));
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    assert!(calls.contains("plugin link") && !calls.contains("herdr-radar"));
    file(&managed, "#!/bin/sh\necho herdr 0.8.0\n");
    let second = run(&mut cmd, true);
    assert!(second.contains("Herdr upgraded (0.9.5)"));
    let path = format!(
        "{}/.local/bin:{}/bin:/usr/bin:/bin",
        root.display(),
        root.display()
    );
    assert!(!run(cmd.env("PATH", path), true).contains("open a new shell"));
    assert_eq!(
        fs::read_to_string(root.join("downloads"))
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[test]
fn installer_failures_are_closed() {
    let tmp = home();
    let root = tmp.path();
    fixture(root);
    candidate(root, "0.8.0");
    let mut cmd = setup(root);
    for (case, message) in [
        ("fail", "cannot download"),
        ("empty", "empty installer"),
        ("old", "Herdr install failed"),
    ] {
        let text = run(cmd.env("CASE", case), false);
        assert!(text.contains(message), "{text}");
        assert!(!root.join(".local/bin/herdr").exists());
        assert!(!root.join("executed").exists());
        assert!(
            text.lines()
                .rfind(|s| s.starts_with("@step "))
                .unwrap()
                .contains("failed Set up the environment")
        );
    }
}

#[test]
fn path_binary_precedes_managed_leftover() {
    let tmp = home();
    let root = tmp.path();
    fixture(root);
    let bin = root.join("bin/herdr");
    file(
        &root.join(".local/bin/herdr"),
        "#!/bin/sh\ntouch \"$HOME/leftover\"\necho herdr 0.8.0\n",
    );
    file(&bin, "#!/bin/sh\necho herdr dev-build\n");
    let mut cmd = setup(root);
    cmd.env("ORCH_ENV", "none").args(["--env", "herdr"]);
    assert!(run(&mut cmd, false).contains("reports no readable version"));
    candidate(root, "0.9.5");
    fs::copy(root.join("candidate"), bin).unwrap();
    let text = run(&mut cmd, true);
    assert!(text.contains("Herdr Sidebar Icons"));
    assert!(!root.join("leftover").exists());
    assert!(!root.join("downloads").exists());
    assert!(
        fs::read_to_string(root.join("calls"))
            .unwrap()
            .contains("plugin link")
    );
}

fn source(root: &Path) {
    let dir = root.join("source");
    fs::create_dir(&dir).unwrap();
    for path in [
        "install-paths",
        "config/orchestration.toml.example",
        "snippets/CLAUDE.md.snippet",
        "env/herdr/agents-plugin/font/HerdrSidebarIcons-Regular.ttf",
    ] {
        let target = dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(path, target).unwrap();
    }
    commit_fixture(root, &dir);
}

fn commit_fixture(root: &Path, dir: &Path) {
    for args in [
        &["init", "-q", "-b", "fixture"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "fixture",
        ],
    ] {
        assert!(
            Command::new("git")
                .env_clear()
                .env("HOME", root)
                .env("PATH", "/usr/bin:/bin")
                .current_dir(dir)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
}

#[test]
fn slow_herdr_download_finishes() {
    let tmp = home();
    let root = tmp.path();
    fixture(root);
    candidate(root, "0.9.5");
    run(setup(root).env("CASE", "slow"), true);
}

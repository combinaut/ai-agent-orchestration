use super::*;

fn install(kit: &Kit, release: &Path) {
    script(
        &kit.file("curl"),
        r#"
while [ "$1" != -o ]; do shift; done
case "$3" in
  *.sha256) shasum -a 256 "$RELEASE" > "$2" || sha256sum "$RELEASE" > "$2";;
  *) cp "$RELEASE" "$2";;
esac"#,
    );
    let output = Command::new("/bin/bash")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/get.sh"))
        .env_clear()
        .env("HOME", kit.dir.path())
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", kit.dir.path().display()),
        )
        .env("RELEASE", release)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    script(&kit.file("curl"), CURL);
}

#[test]
fn foreign_program_survives_installs_and_update() {
    let kit = Kit::new(DIRECT);
    script(&kit.exe, "echo user-tool");
    let original = fs::read(&kit.exe).unwrap();
    install(&kit, &kit.file("download"));
    install(&kit, Path::new(env!("CARGO_BIN_EXE_orch")));
    kit.run("apply", true);
    assert_eq!(
        fs::read(kit.exe.with_extension("previous")).unwrap(),
        original
    );
    assert!(!kit.exe.with_file_name(".orch.previous.owner").exists());
    assert!(kit.exe.with_file_name(".orch.previous.1.owner").exists());
}

#[test]
fn local_build_keeps_owned_backup_and_reports_new_path() {
    let kit = Kit::new(DIRECT);
    fs::remove_file(&kit.exe).unwrap();
    install(&kit, &kit.file("download"));
    let binary = Path::new(env!("CARGO_BIN_EXE_orch"));
    install(&kit, binary);
    let owned = kit.exe.with_extension("previous");
    let original = fs::read(&owned).unwrap();
    fs::remove_file(&kit.exe).unwrap();
    copy_executable(binary, &kit.exe);
    let local = fs::read(&kit.exe).unwrap();
    let output = kit.run("apply", true);
    let backup = kit.exe.with_file_name("orch.previous.1");
    assert_eq!(fs::read(owned).unwrap(), original);
    assert_eq!(fs::read(&backup).unwrap(), local);
    assert!(!kit.exe.with_file_name(".orch.previous.1.owner").exists());
    assert!(String::from_utf8_lossy(&output.stdout).contains(&backup.display().to_string()));
    assert_eq!(
        fs::read(&kit.exe).unwrap(),
        fs::read(kit.file("download")).unwrap()
    );
}

#[test]
fn five_updates_rotate_only_owned_backups() {
    let kit = Kit::new(DIRECT);
    let foreign = kit.exe.with_extension("previous");
    fs::write(&foreign, b"sentinel").unwrap();
    let backup = kit.exe.with_file_name("orch.previous.1");
    fs::remove_file(&kit.exe).unwrap();
    for version in 1..=5 {
        install(&kit, Path::new(env!("CARGO_BIN_EXE_orch")));
        script(&kit.file("download"), &format!("{NEW}\n# {version}"));
        kit.run("apply", true);
        assert_eq!(fs::read(&foreign).unwrap(), b"sentinel");
        assert_eq!(
            backup.metadata().unwrap().len(),
            Path::new(env!("CARGO_BIN_EXE_orch"))
                .metadata()
                .unwrap()
                .len()
        );
        assert!(!kit.exe.with_file_name("orch.previous.2").exists());
        assert!(kit.exe.with_file_name(".orch.previous.1.owner").exists());
    }
}

#[test]
fn direct_update_preserves_existing_previous_file() {
    let kit = Kit::new(DIRECT);
    let old = kit.exe.metadata().unwrap().len();
    let previous = kit.exe.with_extension("previous");
    fs::write(&previous, b"sentinel").unwrap();
    kit.run("apply", true);
    assert!(!kit.file(".orch/state/update.refresh").exists());
    assert_eq!(fs::read(&previous).unwrap(), b"sentinel");
    let unique = kit.exe.with_file_name("orch.previous.1");
    assert_eq!(unique.metadata().unwrap().len(), old);
}

#[test]
fn setup_failure_after_swap_tells_user_to_run_setup() {
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("download"),
        r#"case "$1" in
 --version) echo "orch 99.0.0";;
 setup) echo "broken setup"; exit 1;;
 *) exit 1;;
esac"#,
    );
    let out = kit.run("apply", false);
    assert_eq!(
        fs::read_to_string(kit.file(".orch/state/update.refresh")).unwrap(),
        "v99.0.0"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("v99.0.0"), "{err}");
    assert!(err.contains("orch setup"), "{err}");
}

#[test]
fn retry_finishes_pending_refresh() {
    let kit = Kit::new(DIRECT);
    let state = kit.file(".orch/state");
    fs::create_dir_all(&state).unwrap();
    fs::write(
        state.join("update.refresh"),
        format!("v{}", env!("CARGO_PKG_VERSION")),
    )
    .unwrap();
    script(
        &kit.file("curl"),
        &CURL.replace("99.0.0", env!("CARGO_PKG_VERSION")),
    );
    assert!(!String::from_utf8_lossy(&kit.run("check", true).stdout).contains("up to date"));
    script(&kit.file("git"), "exit 1");
    let out = kit.run("apply", false);
    assert!(String::from_utf8_lossy(&out.stderr).contains("Run orch setup to finish."));
    script(&kit.exe, NEW);
    let out = kit.run("apply", true);
    assert!(String::from_utf8_lossy(&out.stdout).contains("Updated"));
    assert!(!state.join("update.refresh").exists());
}

#[test]
fn interrupted_refresh_reports_recovery() {
    use rustix::process::{Pid, Signal, kill_process};
    use std::process::Stdio;
    let kit = Kit::new(DIRECT);
    script(
        &kit.file("download"),
        &NEW.replace("echo refreshed >> \"$HOME/calls\"", "exec /bin/sleep 10"),
    );
    let mut child = kit
        .command("apply")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for_refresh(child.stdout.take().unwrap());
    kill_process(
        Pid::from_raw(child.id().try_into().unwrap()).unwrap(),
        Signal::INT,
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Run orch setup to finish."),
        "{out:?}"
    );
    assert!(kit.file(".orch/state/update.refresh").exists());
}

fn wait_for_refresh(stdout: std::process::ChildStdout) {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::io::{BufRead, BufReader};
    let mut output = BufReader::new(stdout);
    let mut line = String::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !line.contains("Refreshing skills and hooks") {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        let mut fd = [PollFd::new(output.get_ref(), PollFlags::IN)];
        if output.buffer().is_empty() {
            assert_ne!(
                poll(&mut fd, Some(&remaining.try_into().unwrap())).unwrap(),
                0
            );
        }
        line.clear();
        assert_ne!(output.read_line(&mut line).unwrap(), 0);
    }
}

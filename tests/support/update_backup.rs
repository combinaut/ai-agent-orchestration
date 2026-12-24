use super::*;
#[test]
fn five_updates_rotate_only_owned_backups() {
    let kit = Kit::new(DIRECT);
    let foreign = kit.exe.with_extension("previous");
    fs::write(&foreign, b"sentinel").unwrap();
    let backup = kit.exe.with_file_name("orch.previous.1");
    for version in 1..=5 {
        if version > 1 {
            copy_executable(Path::new(env!("CARGO_BIN_EXE_orch")), &kit.exe);
        }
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
    }
}

#[test]
fn direct_update_preserves_existing_previous_file() {
    let kit = Kit::new(DIRECT);
    let old = kit.exe.metadata().unwrap().len();
    let previous = kit.exe.with_extension("previous");
    fs::write(&previous, b"sentinel").unwrap();
    kit.run("apply", true);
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
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("v99.0.0"), "{err}");
    assert!(err.contains("orch setup"), "{err}");
}

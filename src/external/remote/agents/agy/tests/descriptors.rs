use super::*;

#[test]
fn proc_requires_readable_descriptors_and_agy_command() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let end = Instant::now() + BUDGET;
    let read = || proc_session(path, Path::new("/root"), end, std::fs::read_link);
    assert_eq!(read(), None);
    std::fs::write(path.join("comm"), "agy\n").unwrap();
    assert_eq!(read(), None);
    std::fs::create_dir(path.join("fd")).unwrap();
    let link = |id, fd: &str| {
        std::os::unix::fs::symlink(
            format!("/root/presence/{id}.lock"),
            path.join("fd").join(fd),
        )
        .unwrap();
    };
    link(A, "3");
    std::fs::write(path.join("comm"), "other\n").unwrap();
    assert_eq!(read(), None);
    std::fs::write(path.join("comm"), "agy\n").unwrap();
    assert_eq!(read(), Some(A.to_owned()));
    link(B, "4");
    assert_eq!(read(), None);
}

#[test]
fn proc_rechecks_the_command_after_reading_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let command = path.join("comm");
    std::fs::write(&command, "agy\n").unwrap();
    std::fs::create_dir(path.join("fd")).unwrap();
    std::fs::write(path.join("fd/3"), "").unwrap();
    let result = proc_session(path, Path::new("/root"), Instant::now() + BUDGET, |_| {
        std::fs::write(&command, "zsh\n").unwrap();
        Ok(format!("/root/presence/{A}.lock").into())
    });
    assert_eq!(result, None);
}

#[test]
fn proc_skips_a_descriptor_closed_during_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    std::fs::write(path.join("comm"), "agy\n").unwrap();
    std::fs::create_dir(path.join("fd")).unwrap();
    std::fs::write(path.join("fd/3"), "").unwrap();
    std::os::unix::fs::symlink(format!("/root/presence/{A}.lock"), path.join("fd/4")).unwrap();
    let result = proc_session(path, Path::new("/root"), Instant::now() + BUDGET, |fd| {
        if fd.ends_with("3") {
            std::fs::remove_file(&fd).unwrap();
        }
        std::fs::read_link(fd)
    });
    assert_eq!(result.as_deref(), Some(A));
}

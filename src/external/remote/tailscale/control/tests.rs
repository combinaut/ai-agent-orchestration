use super::*;
#[test]
fn bundled_cli_runs_when_path_has_no_launcher() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let app = home.path().join("Tailscale.app/Contents/MacOS/Tailscale");
    std::fs::create_dir_all(app.parent().unwrap()).unwrap();
    assert_eq!(
        locate(None, &app).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    std::fs::write(&app, "#!/bin/sh\necho \"$*\"\n").unwrap();
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut cmd = locate(None, &app).unwrap();
    cmd.env_clear()
        .env("HOME", home.path())
        .env("PATH", home.path())
        .args(["status", "--json"]);
    assert_eq!(capture(cmd, LIMIT).unwrap(), b"status --json\n");
}

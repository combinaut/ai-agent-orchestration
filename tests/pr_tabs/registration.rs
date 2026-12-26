use super::pr_tabs_fixture::{CONFIG, orch};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn chrome_launches_the_registered_host_with_one_allowed_origin() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let profile = root.join("Chrome Profile");
    fs::create_dir(&profile).unwrap();
    let launcher = root.join("with 'space'/pr-tabs-host");
    let executable = root.join("orch 'test'");
    fs::write(root.join("config.toml"), CONFIG).unwrap();
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_orch"), &executable).unwrap();
    super::pr_tabs_fixture::executable(&root.join("gh"), "#!/bin/sh\nexit 0\n");
    register(root, &profile, &launcher, &executable);
    assert_gh_path(root, &launcher);
    assert!(fs::read_to_string(&launcher).unwrap().contains(&format!(
        "export ORCH_HOME='{}'",
        root.join("kit").display()
    )));

    let manifest = profile.join("NativeMessagingHosts/orch.pr_tabs.json");
    let id = include_str!("../../chrome/pr-tabs/extension.id").trim();
    let parsed: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(parsed["name"], "orch.pr_tabs");
    assert_eq!(parsed["path"], json!(launcher));
    assert_eq!(parsed["type"], "stdio");
    assert_eq!(
        parsed["allowed_origins"],
        json!([format!("chrome-extension://{id}/")])
    );
    assert_eq!(mode(&manifest), 0o644);
    assert_eq!(mode(&launcher), 0o755);
    let modified = fs::metadata(&manifest).unwrap().modified().unwrap();
    register(root, &profile, &launcher, &executable);
    assert_eq!(
        fs::metadata(&manifest).unwrap().modified().unwrap(),
        modified
    );

    fs::set_permissions(&launcher, fs::Permissions::from_mode(0o644)).unwrap();
    register(root, &profile, &launcher, &executable);
    assert_eq!(mode(&launcher), 0o755);
    launch(root, &launcher, id);
}

fn assert_gh_path(root: &Path, launcher: &Path) {
    let script = fs::read_to_string(launcher).unwrap();
    assert!(
        script.contains(&format!("export PATH='{}:", root.display())),
        "{script}"
    );
}

fn launch(root: &Path, launcher: &Path, id: &str) {
    let request = br#"{"type":"settings"}"#;
    let mut child = Command::new(launcher)
        .env_clear()
        .env("HOME", root)
        .arg(format!("chrome-extension://{id}/"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input
        .write_all(&u32::try_from(request.len()).unwrap().to_ne_bytes())
        .unwrap();
    input.write_all(request).unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: Value = serde_json::from_slice(&output.stdout[4..]).unwrap();
    assert_eq!(reply["org"], "acme");
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn register(root: &Path, profile: &Path, launcher: &Path, executable: &Path) {
    let output = orch(root)
        .env("ORCH_HOME", root.join("kit"))
        .args(["setup", "register-pr-tabs-host", "--chrome-dir"])
        .arg(profile)
        .arg("--launcher")
        .arg(launcher)
        .arg("--orch-bin")
        .arg(executable)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

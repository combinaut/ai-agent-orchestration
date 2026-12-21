use super::{ClaudePaths, env, read};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn saved(paths: &ClaudePaths) -> Option<bool> {
    let socket = env::var_os("HERDR_SOCKET_PATH")?;
    let mut command = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("/usr/bin/shasum");
        cmd.args(["-a", "256"]);
        cmd
    } else {
        Command::new("/usr/bin/sha256sum")
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sent = child.stdin.take()?.write_all(socket.as_encoded_bytes());
    let output = child.wait_with_output().ok()?;
    sent.ok()?;
    if !output.status.success() {
        return None;
    }
    let id = std::str::from_utf8(output.stdout.get(..16)?).ok()?;
    let file = paths.root().join(format!("agent-order-{id}.json"));
    match read(&file)?["options"]["icons"].as_str()? {
        "Font" => Some(true),
        "Off" | "Text" => Some(false),
        _ => None,
    }
}

pub(super) fn enabled(paths: &ClaudePaths) -> bool {
    if env::var("PYTHONIOENCODING")
        .is_ok_and(|v| !v.is_empty() && !v.to_lowercase().starts_with("utf"))
    {
        return false;
    }
    if let Some(choice) = saved(paths) {
        return choice;
    }
    let dir = if cfg!(target_os = "macos") {
        "Library/Fonts"
    } else {
        ".local/share/fonts"
    };
    env::var_os("SSH_CONNECTION").is_none_or(|v| v.is_empty())
        && paths
            .home()
            .join(dir)
            .join("HerdrSidebarIcons-Regular.ttf")
            .is_file()
}

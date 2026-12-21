use super::{ClaudePaths, env, read};
use sha2::{Digest, Sha256};

fn saved(paths: &ClaudePaths) -> Option<bool> {
    let socket = env::var_os("HERDR_SOCKET_PATH")?;
    let hash = Sha256::digest(socket.as_encoded_bytes());
    let id = u64::from_be_bytes(hash[..8].try_into().ok()?);
    let file = paths.root().join(format!("agent-order-{id:016x}.json"));
    match read(&file)?["options"]["icons"].as_str()? {
        "Font" => Some(true),
        "Off" | "Text" => Some(false),
        _ => None,
    }
}

pub(crate) fn enabled(paths: &ClaudePaths) -> bool {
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

use super::{ClaudePaths, env, read};

fn saved(paths: &ClaudePaths) -> Option<bool> {
    let socket = env::var_os("HERDR_SOCKET_PATH")?;
    let file = crate::external::sidebar::order_path(paths.root(), std::path::Path::new(&socket));
    match read(&file)?["options"]["icons"].as_str()? {
        "Font" => Some(true),
        "Off" | "Text" => Some(false),
        _ => None,
    }
}

pub(super) fn enabled(paths: &ClaudePaths) -> bool {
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

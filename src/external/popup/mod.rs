use crate::domain::settings::{Error, Result};
use std::{env, path::Path, process::Command};

fn editor() -> Command {
    for key in ["VISUAL", "EDITOR"] {
        if let Ok(value) = env::var(key)
            && let Some((exe, args)) = value.split_whitespace().collect::<Vec<_>>().split_first()
        {
            let mut command = Command::new(exe);
            command.args(args);
            return command;
        }
    }
    if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg("-t");
        return command;
    }
    Command::new("xdg-open")
}

pub(crate) fn edit(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Err(Error("No settings file to open.".into()));
    }
    let status = editor()
        .arg(path.canonicalize().map_err(|e| Error(e.to_string()))?)
        .status()
        .map_err(|e| Error(format!("Cannot open editor: {e}")))?;
    if !status.success() {
        return Err(Error(format!("Editor exited with {status}")));
    }
    Ok(())
}

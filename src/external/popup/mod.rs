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

mod session;
pub(crate) use session::{Session, occupied, open, open_with};

pub(crate) fn now() -> f64 {
    jiff::Timestamp::now().as_duration().as_secs_f64()
}

pub(crate) fn try_lock(path: &Path) -> std::io::Result<std::fs::File> {
    let file = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path)?;
    file.try_lock().map_err(std::io::Error::from)?;
    Ok(file)
}
mod pane;
pub(crate) use pane::Pane;

pub(crate) fn lock(path: &Path) -> std::io::Result<std::fs::File> {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    loop {
        match try_lock(path) {
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(2) =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

#[test]
fn lock_waits_for_a_writer() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let held = lock(file.path()).unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        drop(held);
    });
    let _next = lock(file.path()).unwrap();
    release.join().unwrap();
}

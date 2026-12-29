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

pub(crate) fn open_url(url: &str) -> std::result::Result<(), String> {
    open_browser(url, None)
}

pub(crate) fn open_url_in(url: &str, macos_app: &str) -> std::result::Result<(), String> {
    open_browser(url, Some(macos_app))
}

fn open_browser(url: &str, macos_app: Option<&str>) -> std::result::Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Refused non-web link.".into());
    }
    if cfg!(target_os = "macos") {
        let args: Vec<&str> = match macos_app {
            Some(app) => vec!["-a", app, url],
            None => vec![url],
        };
        run_opener("/usr/bin/open", &args)
    } else {
        run_opener("xdg-open", &[url])
    }
}

fn run_opener(program: &str, args: &[&str]) -> std::result::Result<(), String> {
    use std::time::Duration;
    use subprocess::{Exec, Redirection};

    let child = Exec::cmd(program)
        .args(args.iter().copied())
        .stdin(Redirection::Null)
        .stdout(Redirection::Null)
        .stderr(Redirection::Null)
        .start()
        .map_err(|_| "Could not open link in browser.".to_owned())?;
    let Ok(Some(status)) = child.wait_timeout(Duration::from_secs(5)) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Could not open link in browser.".into());
    };
    status
        .success()
        .then_some(())
        .ok_or_else(|| "Could not open link in browser.".into())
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

#[test]
fn opener_passes_url_as_single_argument_and_reports_failure() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("args.txt");
    let fake = dir.path().join("fake-open");
    fs::write(
        &fake,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$1\" > {}\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

    let url = "https://github.com/combinaut/ai-agent-orchestration/issues/362";
    run_opener(fake.to_str().unwrap(), &[url]).unwrap();
    assert_eq!(fs::read_to_string(&log).unwrap(), format!("1\n{url}\n"));
    assert!(run_opener("/usr/bin/false", &[url]).is_err());
    assert!(open_url("file:///etc/passwd").is_err());
}

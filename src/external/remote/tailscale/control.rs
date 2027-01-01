use super::{Status, parse, process::capture};
use crate::external::remote::route::{self, Control, Route};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(5);

fn cli() -> io::Result<Command> {
    let app = std::path::Path::new("/Applications/Tailscale.app/Contents/MacOS/Tailscale");
    locate(which::which("tailscale").ok(), app)
}

fn locate(path: Option<std::path::PathBuf>, app: &std::path::Path) -> io::Result<Command> {
    path.or_else(|| which::which(app).ok()).map(Command::new).ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Open Tailscale. In Settings → CLI integration → Show me how, select Install Now. For the App Store version, put Tailscale in Applications.")
    })
}

pub(in crate::external::remote) fn command(args: &[&str]) -> io::Result<Vec<u8>> {
    let mut cmd = cli()?;
    cmd.args(args);
    capture(cmd, LIMIT)
}

pub(in crate::external::remote) fn status() -> io::Result<Status> {
    let bytes = command(&["status", "--json"])?;
    parse(&serde_json::from_slice(&bytes).map_err(|_| super::unknown())?)
}

pub(in crate::external::remote) fn browser(url: &str) -> io::Result<()> {
    if !crate::tui::remote::allowed(url) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut cmd = Command::new(if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    });
    cmd.arg(url);
    capture(cmd, LIMIT).map(drop)
}

pub(in crate::external::remote) struct Serve;
pub(in crate::external::remote) struct Lease(Child, Option<Child>);

impl Lease {
    pub(in crate::external::remote) fn ended(&mut self) -> io::Result<bool> {
        let Some(child) = &mut self.1 else {
            return Ok(true);
        };
        Ok(child.try_wait()?.is_some())
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        use rustix::process::{Pid, Signal, kill_process_group};
        let _ = kill_process_group(Pid::from_child(&self.0), Signal::KILL);
        drop(self.0.stdin.take());
        let _ = self.0.wait();
        if let Some(child) = &mut self.1 {
            let _ = child.wait();
        }
    }
}

pub(crate) fn watch() -> io::Result<()> {
    use rustix::fs::{FileType, fstat};
    use rustix::process::{Signal, getpgrp, getpid, kill_process_group};
    if getpid() != getpgrp()
        || FileType::from_raw_mode(fstat(io::stdin())?.st_mode) != FileType::Fifo
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let _ = io::stdin().read(&mut [0; 1]);
    kill_process_group(getpid(), Signal::KILL)?;
    Ok(())
}

pub(in crate::external::remote) enum ProbeError {
    Miss(io::Error),
    Changed(io::Error),
}

impl Serve {
    pub(in crate::external::remote) fn probe(host: &str) -> Result<Route, ProbeError> {
        use ProbeError::{Changed, Miss};
        let Status::Ready(id) = status().map_err(Miss)? else {
            return Err(Changed(io::Error::other(
                "Sign in to Tailscale on this Mac and try again.",
            )));
        };
        if id.host != host {
            return Err(Changed(io::Error::other(format!(
                "The Mac name changed. Restore {host:?} in Tailscale, then run orch remote off. To keep the new name, check Serve, restore any previous proxy manually and move {} aside.",
                route::FILE
            ))));
        }
        let bytes = command(&["serve", "status", "--json"]).map_err(Miss)?;
        let config = super::serve_config(&bytes).map_err(Miss)?;
        route::read(&config, host).map_err(Changed)
    }
}

impl Control for Serve {
    type Guard = Lease;

    fn status(&self, host: &str) -> io::Result<Route> {
        Self::probe(host).map_err(|error| match error {
            ProbeError::Changed(e) | ProbeError::Miss(e) => e,
        })
    }

    fn off(&self) -> io::Result<()> {
        command(&["serve", "--https=443", "off"]).map(drop)
    }

    fn restore(&self, target: &str) -> io::Result<()> {
        command(&["serve", "--bg", "--https=443", target]).map(drop)
    }

    fn start(&self, port: u16) -> io::Result<Lease> {
        let child = Command::new(std::env::current_exe()?)
            .args(["remote", "watch-route"])
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut lease = Lease(child, None);
        let group = i32::try_from(lease.0.id()).map_err(io::Error::other)?;
        lease.1 = Some(
            cli()?
                .args(["serve", "--https=443", &route::target(port)])
                .process_group(group)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?,
        );
        Ok(lease)
    }
}

impl Serve {
    pub(in crate::external::remote) fn ready(&self, host: &str, port: u16) -> io::Result<()> {
        let until = Instant::now() + LIMIT;
        while Instant::now() < until {
            match self.status(host)? {
                Route::Live(url) if url == route::target(port) => return Ok(()),
                Route::Free => std::thread::sleep(Duration::from_secs(2)),
                _ => return Err(route::unknown()),
            }
        }
        Err(io::Error::other(
            "The private route did not open. Check Tailscale and try again.",
        ))
    }
}

pub(in crate::external::remote) fn sign_in() -> io::Result<()> {
    match command(&["login"]) {
        Err(e) if e.kind() == io::ErrorKind::TimedOut => (),
        result => {
            result?;
        }
    }
    let bytes = command(&["status", "--json"])?;
    let data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| super::unknown())?;
    if matches!(parse(&data)?, Status::Ready(_)) {
        return Ok(());
    }
    let url = data["AuthURL"].as_str().ok_or_else(super::unknown)?;
    browser(url).map_err(|_| io::Error::other("Open Tailscale on this Mac to finish signing in."))
}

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

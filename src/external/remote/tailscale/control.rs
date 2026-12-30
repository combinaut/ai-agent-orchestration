use super::{Status, parse, process::capture};
use crate::external::remote::route::{self, Control, Route};
use std::{
    io::{self, Read},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(5);

pub(in crate::external::remote) fn command(args: &[&str]) -> io::Result<Vec<u8>> {
    let mut cmd = Command::new("tailscale");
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

impl Control for Serve {
    type Guard = Lease;

    fn status(&self, host: &str) -> io::Result<Route> {
        if !matches!(status()?,Status::Ready(id) if id.host==host) {
            return Err(io::Error::other(
                "The Mac name changed. Check Tailscale before restoring the route.",
            ));
        }
        let bytes = command(&["serve", "status", "--json"])?;
        let config = serde_json::from_slice(&bytes).map_err(|_| route::unknown())?;
        route::read(&config, host)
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
            Command::new("tailscale")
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

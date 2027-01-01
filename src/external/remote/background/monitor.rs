use super::{Config, FAULT, Folder, HEALTH};
use crate::external::remote::{
    guide::monitor::{Probes, identity},
    route::{self, Control, Route},
    site::Site,
    tailscale::{
        control::{Lease, ProbeError, Serve},
        process,
    },
};
use std::{
    io,
    sync::{Arc, atomic::AtomicBool, mpsc::Receiver},
    time::Duration,
};

fn ensure(
    folder: &Folder,
    site: &Site,
    port: u16,
    approved: &Route,
    lease: &mut Option<Lease>,
    probes: &mut Probes,
) -> io::Result<()> {
    if lease.is_some() {
        match probes.check(lease, site, port) {
            Ok(()) => return Ok(()),
            Err(ProbeError::Miss(error)) => return Err(error),
            Err(ProbeError::Changed(_)) => drop(lease.take()),
        }
    }
    *probes = Probes::default();
    identity(site)?;
    let host = &site.host;
    route::recover(folder, &Serve)?;
    let found = Serve.status(host)?;
    if found != *approved && found != Route::Free {
        let (Route::Live(target) | Route::Private(target)) = found else {
            return Err(route::unknown());
        };
        return Err(io::Error::other(format!(
            "Another service uses the address: {target}"
        )));
    }
    let child = route::open(folder, &Serve, host, port, &found)?;
    Serve.ready(host, port)?;
    *lease = Some(child);
    Ok(())
}

pub(super) fn fault(folder: &Folder, error: &io::Error) -> io::Result<()> {
    let message: String = error.to_string().chars().take(512).collect();
    folder.replace(FAULT, message.as_bytes())?;
    folder.replace(HEALTH, message.as_bytes())
}

pub(super) fn follow(
    folder: &Folder,
    site: &Site,
    port: u16,
    config: &Config,
    stop: &Arc<AtomicBool>,
    end: &Receiver<()>,
) -> io::Result<()> {
    let approved = config.previous.clone().map_or(Route::Free, Route::Private);
    let mut lease = None;
    let mut probes = Probes::default();
    let mut delay = 1;
    process::cancel_on(Some(stop.clone()));
    let result = loop {
        let checked = ensure(folder, site, port, &approved, &mut lease, &mut probes);
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            break Ok(());
        }
        let changed = match checked {
            Ok(()) => {
                delay = 2;
                ready(folder)
            }
            Err(error) => {
                drop(lease.take());
                delay = (delay * 2).min(60);
                fault(folder, &error)
            }
        };
        if let Err(error) = changed {
            break Err(error);
        }
        if end.recv_timeout(Duration::from_secs(delay)).is_ok() {
            break Ok(());
        }
    };
    process::cancel_on(None);
    drop(lease);
    process::cleanup(|| route::recover(folder, &Serve))?;
    result
}

fn ready(folder: &Folder) -> io::Result<()> {
    if super::read(folder, HEALTH)? != "Ready" {
        folder.replace(HEALTH, b"Ready")?;
    }
    Ok(())
}

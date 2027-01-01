use super::{App, Control, Route, Serve, Site, Status, Ui, io, route, status};
use crate::external::remote::tailscale::control::{
    Lease, ProbeError,
    ProbeError::{Changed, Miss},
};
use std::time::{Duration, Instant};

pub(in crate::external::remote) fn identity(site: &Site) -> io::Result<()> {
    let Status::Ready(id) = status()? else {
        return Err(io::Error::other(
            "Sign in to Tailscale on this Mac and run orch remote again.",
        ));
    };
    if id.host != site.host || Some(&id.login) != site.login.as_ref() || !id.https {
        return Err(io::Error::other(
            "Tailscale changed. Start orch remote again.",
        ));
    }
    Ok(())
}

pub(super) fn install(ui: &mut Ui, lease: Lease, app: &App, port: u16) {
    let mut missed = 0u8;
    let mut live = Some(lease);
    let mut next = Instant::now() + Duration::from_secs(2);
    let site = app.site.clone();
    ui.monitor = Some(Box::new(move |ui| {
        if Instant::now() < next {
            return Ok(());
        }
        ui.route_warning = None;
        match check(&mut live, &site, port) {
            Ok(()) => missed = 0,
            Err(Miss(error)) => {
                missed = missed.saturating_add(1);
                ui.route_warning = (missed >= 3).then(|| error.to_string());
            }
            Err(Changed(error)) => {
                drop(live.take());
                live = Some(reopen(ui, &site, port, error)?);
                missed = 0;
            }
        }
        next = Instant::now() + Duration::from_secs(2);
        Ok(())
    }));
}

fn check(lease: &mut Option<Lease>, site: &Site, port: u16) -> Result<(), ProbeError> {
    if let Some(child) = lease
        && child.ended().map_err(Changed)?
    {
        return Err(Changed(io::Error::other(
            "Tailscale Serve stopped. Press r to reopen the private route.",
        )));
    }
    if Serve::probe(&site.host)? != Route::Live(route::target(port)) {
        return Err(Changed(io::Error::other(
            "The private route changed or closed. Press r to reopen it if free.",
        )));
    }
    Ok(())
}

fn reopen(ui: &mut Ui, site: &Site, port: u16, mut error: io::Error) -> io::Result<Lease> {
    loop {
        ui.retry(&error.to_string())?;
        ui.draw(
            "Open the private route",
            "Checking the private route…",
            "Esc quit",
        )?;
        match restart(site, port) {
            Ok(lease) => return Ok(lease),
            Err(e) => error = e,
        }
    }
}

fn restart(site: &Site, port: u16) -> io::Result<Lease> {
    identity(site)?;
    if Serve.status(&site.host)? != Route::Free {
        return Err(io::Error::other(
            "The address is in use. Free it in Tailscale Serve before retrying, or quit.",
        ));
    }
    let lease = Serve.start(port)?;
    Serve.ready(&site.host, port)?;
    Ok(lease)
}

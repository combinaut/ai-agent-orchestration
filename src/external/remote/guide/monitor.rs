use super::{App, Control, Route, Serve, Site, Status, Ui, io, route, status};
use crate::external::remote::tailscale::control::Lease;
use std::time::{Duration, Instant};

pub(super) fn identity(site: &Site) -> io::Result<()> {
    let Status::Ready(id) = status()? else {
        return Err(io::Error::other(
            "Sign in to Tailscale and run orch remote again.",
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
        missed = match check(&mut live, &site, port) {
            Ok(true) => 0,
            Ok(false) => missed.saturating_add(1),
            Err(error) => {
                ui.route_warning = false;
                drop(live.take());
                live = Some(reopen(ui, &site, port, error)?);
                0
            }
        };
        ui.route_warning = missed >= 3;
        next = Instant::now() + Duration::from_secs(2);
        Ok(())
    }));
}

fn check(lease: &mut Option<Lease>, site: &Site, port: u16) -> io::Result<bool> {
    if let Some(child) = lease
        && child.ended()?
    {
        return Err(io::Error::other(
            "Tailscale Serve stopped. Press r to reopen the private route.",
        ));
    }
    let Ok(current) = Serve.status(&site.host) else {
        return Ok(false);
    };
    if current != Route::Live(route::target(port)) {
        return Err(io::Error::other(
            "The private route changed or closed. Press r to reopen it if free.",
        ));
    }
    Ok(true)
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

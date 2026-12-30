use super::{
    auth::Auth,
    clock,
    devices::{DeviceFile, Error},
    folder::Folder,
    http::{self, App},
    instance::Instance,
    log::{Log, MAX_PAGES},
    route::{self, Control, Route},
    server::{accept, bind, webauthn},
    site::Site,
    tailscale::{
        Identity, Status,
        control::{Serve, status},
    },
};
use crate::tui::remote::{Problem, Ui};
use std::{io, path::PathBuf, sync::Arc};
use tokio::{net::TcpListener, runtime::Runtime};

mod running;
mod setup;

pub(crate) fn guide(state: PathBuf, runtime: &Runtime) -> io::Result<()> {
    let folder = Folder::open(state)?;
    let instance = Instance::take(&folder)?.ok_or_else(|| io::Error::other(Error::Running))?;
    route::recover(&folder, &Serve)?;
    let mut ui = Ui::enter()?;
    match begin(&mut ui, &folder, &instance, runtime) {
        Ok(()) => Ok(()),
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
        Err(Error::Damaged(path, _)) => Err(io::Error::other(
            Problem::Damaged(&path.to_string_lossy()).text(),
        )),
        Err(Error::Log(_)) => Err(io::Error::other(
            Problem::Log(&folder.path("log.db").to_string_lossy()).text(),
        )),
        Err(e) => Err(io::Error::other(e)),
    }
}

fn begin(
    ui: &mut Ui,
    folder: &Folder,
    instance: &Instance,
    runtime: &Runtime,
) -> Result<(), Error> {
    let file = DeviceFile::of_any_host(folder.clone());
    let id = setup::setup(ui, &file, instance)?;
    let approved = approve(ui, &id)?;
    let listener = listen(ui, runtime)?;
    let site = Site::new(8765, Some((id.host.clone(), id.login)))?;
    let (rp, host) = webauthn(&site.origin)?;
    let log = Arc::new(Log::new(folder.clone(), MAX_PAGES));
    let devices = DeviceFile::new(folder.clone(), host);
    let (auth, _) = Auth::new(rp, devices, log.clone(), None, clock::now())?;
    let app = App::new(site, auth);
    let result = run(ui, folder, runtime, listener, &app, &approved);
    log.write_stopped();
    result.map_err(Error::Io)
}

fn listen(ui: &mut Ui, runtime: &Runtime) -> io::Result<TcpListener> {
    loop {
        match runtime.block_on(bind(8765)) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => ui.retry(&Problem::Port.text())?,
            result => return result,
        }
    }
}

fn approve(ui: &mut Ui, id: &Identity) -> io::Result<Route> {
    loop {
        let (approved, message, yes) = match Serve.status(&id.host) {
            Ok(Route::Free) => {
                let text = concat!(
                    "? May orch open a private route?\n",
                    "Only your own devices can use it.\n",
                    "It closes when orch remote stops."
                );
                (Route::Free, text.to_owned(), "Yes, open it")
            }
            Ok(Route::Private(url)) => {
                let text = Problem::Replace(&url).text();
                (Route::Private(url), text, "Yes, replace it")
            }
            _ => {
                ui.retry(&Problem::Unknown.text())?;
                continue;
            }
        };
        ui.confirm("Open the private route", &message, yes)?;
        return Ok(approved);
    }
}

fn run(
    ui: &mut Ui,
    folder: &Folder,
    runtime: &Runtime,
    listener: TcpListener,
    app: &App,
    approved: &Route,
) -> io::Result<()> {
    let host = &app.site.host;
    let Status::Ready(id) = status()? else {
        return Err(io::Error::other("Sign in again."));
    };
    if &id.host != host || Some(&id.login) != app.site.login.as_ref() || !id.https {
        return Err(io::Error::other(
            "Tailscale changed. Start orch remote again.",
        ));
    }
    let server = runtime.spawn(accept(listener, http::router(app.clone())));
    let follow = runtime.spawn(app.clone().follow_devices());
    std::thread::scope(|scope| {
        let handle = server.abort_handle();
        scope.spawn(|| runtime.block_on(server));
        let result = active(ui, folder, app, approved);
        finish(|| route::recover(folder, &Serve), || handle.abort())?;
        follow.abort();
        result
    })
}

fn active(ui: &mut Ui, folder: &Folder, app: &App, approved: &Route) -> io::Result<()> {
    ui.draw(
        "Open the private route",
        "Checking the private route…",
        "Esc quit",
    )?;
    let host = &app.site.host;
    let _lease = route::open(folder, &Serve, host, 8765, approved)?;
    Serve.ready(host, 8765)?;
    running::run(ui, app, folder)
}

fn finish(close: impl FnOnce() -> io::Result<()>, stop: impl FnOnce()) -> io::Result<()> {
    let result = close();
    stop();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn teardown_attempts_route_before_stopping_listener_even_on_error() {
        let closed = std::cell::Cell::new(false);
        let result = finish(
            || {
                closed.set(true);
                Err(io::Error::other("off incomplete"))
            },
            || assert!(closed.get()),
        );
        assert!(result.is_err());
    }
}

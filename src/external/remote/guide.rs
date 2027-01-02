use super::{
    auth::Auth,
    clock,
    devices::{DeviceFile, Error},
    folder::Folder,
    http::{self, App},
    instance::Instance,
    log::{Log, MAX_PAGES},
    route::{self, Control, Route},
    server::{accept, bind, configured_stay, shutdown, webauthn},
    site::Site,
    store::Store,
    tailscale::{
        Identity, Status,
        control::{Serve, status},
        process,
    },
};
use crate::tui::remote::{Problem, Ui};
use std::{io, path::PathBuf, sync::Arc};
use tokio::{net::TcpListener, runtime::Runtime};

pub(super) mod control;
pub(super) mod monitor;
mod panel;
pub(crate) use panel::panel;
mod running;
mod setup;

pub(crate) fn guide(state: PathBuf, runtime: &Runtime, port: u16) -> io::Result<()> {
    let folder = Folder::open(state.clone())?;
    if super::background::enabled(&folder)? {
        return control::attached(&folder);
    }
    let instance = Instance::take(&folder)?.ok_or_else(|| io::Error::other(Error::Running))?;
    route::recover(&folder, &Serve)?;
    let ui = Ui::enter()?;
    process::cancel_on(Some(ui.stop.clone()));
    let result = begin(ui, &folder, &instance, runtime, port);
    process::cancel_on(None);
    match result {
        Ok(true) => {
            drop(instance);
            super::background::on(state, false)?;
            println!("Sharing in the background. You can close this window.");
            Ok(())
        }
        Ok(false) => Ok(()),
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
    mut ui: Ui,
    folder: &Folder,
    instance: &Instance,
    runtime: &Runtime,
    port: u16,
) -> Result<bool, Error> {
    let file = DeviceFile::of_any_host(folder.clone());
    let id = setup::setup(&mut ui, &file, instance)?;
    let approved = approve(&mut ui, &id)?;
    let listener = listen(&mut ui, runtime, port)?;
    let site = Site::new(
        listener.local_addr()?.port(),
        Some((id.host.clone(), id.login)),
    )?;
    let (app, log) = application(folder, site)?;
    let result = run(ui, folder, runtime, listener, &app, &approved);
    runtime.block_on(shutdown(&app, log));
    result.map_err(Error::Io)
}

pub(super) fn application(folder: &Folder, site: Site) -> Result<(App, Arc<Log>), Error> {
    let (rp, host) = webauthn(&site.origin)?;
    let log = Arc::new(Log::new(folder.clone(), MAX_PAGES));
    log.start_uploads();
    let devices = DeviceFile::new(folder.clone(), host);
    let (auth, _) = Auth::new(rp, devices, log.clone(), None, clock::now())?;
    let stay = configured_stay().map_err(io::Error::other)?;
    let sessions = Store::open(folder.clone(), stay, &auth.paired().unwrap_or_default());
    Ok((App::new(site, auth, sessions), log))
}

fn listen(ui: &mut Ui, runtime: &Runtime, port: u16) -> io::Result<TcpListener> {
    loop {
        match runtime.block_on(bind(port)) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                ui.retry(&Problem::Port(port).text())?;
            }
            result => return result,
        }
    }
}

fn approve(ui: &mut Ui, id: &Identity) -> io::Result<Route> {
    loop {
        let title = "Open the private route";
        let host = id.host.clone();
        match panel::check(ui, move || Serve.status(&host))? {
            Ok(Route::Free) => {
                let text = concat!(
                    "? May orch open a private route?\n",
                    "Only your own devices can use it.\n",
                    "It closes when orch remote stops."
                );
                ui.confirm(title, text, "Yes, open it")?;
                return Ok(Route::Free);
            }
            Ok(Route::Private(url)) => return replace(ui, title, url),
            Err(e) => {
                ui.retry(&e.to_string())?;
            }
            Ok(Route::Live(_)) => {
                ui.retry("A foreground route is in use. Stop it in Tailscale Serve or quit.")?;
            }
        }
    }
}

fn replace(ui: &mut Ui, title: &str, url: String) -> io::Result<Route> {
    let text = Problem::Replace(&url).text();
    if ui.choose(title, &text, "No, stop here", "Yes, replace it")? {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(Route::Private(url))
}

fn run(
    mut ui: Ui,
    folder: &Folder,
    runtime: &Runtime,
    listener: TcpListener,
    app: &App,
    approved: &Route,
) -> io::Result<bool> {
    monitor::identity(&app.site)?;
    let port = listener.local_addr()?.port();
    let follow = runtime.spawn(app.clone().follow(|| configured_stay().ok())?);
    let server = runtime.spawn(accept(listener, http::router(app.clone())));
    std::thread::scope(|scope| {
        let handle = server.abort_handle();
        scope.spawn(|| runtime.block_on(server));
        let result = active(&mut ui, folder, app, approved, port);
        drop(ui.monitor.take());
        // Ratatui reports cursor errors to stderr, which can close with the terminal.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(ui)));
        process::cancel_on(None);
        finish(
            || process::cleanup(|| route::recover(folder, &Serve)),
            || handle.abort(),
        )?;
        follow.abort();
        result
    })
}

fn active(
    ui: &mut Ui,
    folder: &Folder,
    app: &App,
    approved: &Route,
    port: u16,
) -> io::Result<bool> {
    ui.draw(
        "Open the private route",
        "Checking the private route…",
        "Esc quit",
    )?;
    let host = &app.site.host;
    let lease = route::open(folder, &Serve, host, port, approved)?;
    Serve.ready(host, port)?;
    monitor::install(ui, lease, app, port);
    super::background::remember(folder, &app.site, approved)?;
    running::run(ui, &control::Window::Here(app), folder)
}

fn finish(close: impl FnOnce() -> io::Result<()>, stop: impl FnOnce()) -> io::Result<()> {
    let result = close().map_err(|error| {
        if error.to_string().contains("orch remote off") {
            return error;
        }
        io::Error::other(format!(
            "{error} When Tailscale works again, run orch remote off to finish recovery."
        ))
    });
    stop();
    result
}

#[cfg(test)]
mod tests;

use super::{Config, ENABLED, Folder, HEALTH, Instance, monitor};
use crate::external::remote::{guide, http, server, site::Site, stop};
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
use tokio::runtime::Runtime;

pub(crate) fn run(state: PathBuf) -> io::Result<()> {
    let folder = Folder::open(state)?;
    if !super::enabled(&folder)? {
        return Ok(());
    }
    let _instance =
        Instance::take(&folder)?.ok_or_else(|| io::Error::other("Remote already runs"))?;
    let Some(bytes) = folder.read(ENABLED, 4096)? else {
        return Ok(());
    };
    let result = start(&folder, &bytes);
    if let Err(error) = &result {
        monitor::fault(&folder, error)?;
    }
    result
}

fn start(folder: &Folder, bytes: &[u8]) -> io::Result<()> {
    let config: Config = serde_json::from_slice(bytes)?;
    folder.replace(HEALTH, b"Starting")?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(2)
        .build()?;
    let listener = runtime.block_on(server::bind(0))?;
    let port = listener.local_addr()?.port();
    let site = Site::new(port, Some((config.host.clone(), config.login.clone())))?;
    let (app, log) = guide::application(folder, site).map_err(io::Error::other)?;
    let entered = runtime.enter();
    let mut signals = stop::requests()?;
    let socket = guide::control::listen(folder)?;
    let follow = runtime.spawn(app.clone().follow(|| server::configured_stay().ok())?);
    let control = runtime.spawn(guide::control::serve(socket, app.clone()));
    let server = runtime.spawn(server::accept(listener, http::router(app.clone())));
    let result = supervise(folder, &app.site, port, &config, &runtime, &mut signals);
    control.abort();
    server.abort();
    follow.abort();
    runtime.block_on(server::shutdown(&app, log));
    drop(entered);
    runtime.shutdown_background();
    result
}

fn supervise(
    folder: &Folder,
    site: &Site,
    port: u16,
    config: &Config,
    runtime: &Runtime,
    signals: &mut tokio::sync::mpsc::Receiver<()>,
) -> io::Result<()> {
    let stop = Arc::new(AtomicBool::new(false));
    let (send, end) = mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let worker_stop = stop.clone();
        let monitor =
            scope.spawn(move || monitor::follow(folder, site, port, config, &worker_stop, &end));
        runtime.block_on(wait(signals, || monitor.is_finished()));
        stop.store(true, Ordering::Relaxed);
        let _ = send.send(());
        monitor
            .join()
            .map_err(|_| io::Error::other("Route monitor stopped"))?
    })
}

async fn wait(signals: &mut tokio::sync::mpsc::Receiver<()>, finished: impl Fn() -> bool) {
    while !finished() {
        if tokio::time::timeout(std::time::Duration::from_secs(1), signals.recv())
            .await
            .is_ok()
        {
            break;
        }
    }
}

use super::{
    auth, clock,
    devices::{DeviceFile, Error},
    folder::Folder,
    http,
    instance::Instance,
    log::{Log, MAX_PAGES},
    site::Site,
    stop,
    store::Store,
    stream::StreamFlag,
};
use crate::{
    domain::remote::{DeviceName, Stay, Window},
    external::settings,
};
use axum::{Extension, Router};
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{io, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};
use webauthn_rs::prelude::{Url, Webauthn, WebauthnBuilder};

/// The pause after a failed accept, for example without free file handles.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

pub(super) async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await
}

pub(crate) struct Options {
    pub(crate) port: u16,
    /// The device to make a pairing code for.
    pub(crate) add: Option<DeviceName>,
    pub(crate) state: PathBuf,
}

pub(super) fn webauthn(origin: &str) -> io::Result<(Webauthn, String)> {
    let url = Url::parse(origin).map_err(io::Error::other)?;
    let host = url.domain();
    let host = host.ok_or_else(|| io::Error::other("invalid origin"))?;
    let webauthn = WebauthnBuilder::new(host, &url).and_then(WebauthnBuilder::build);
    Ok((webauthn.map_err(io::Error::other)?, host.into()))
}

pub(super) fn configured_stay() -> Result<Stay, String> {
    let values = settings::values().map_err(|e| e.to_string())?;
    Stay::of(&values).ok_or_else(|| "unknown remote.stay_signed_in".into())
}

/// Runs until the process gets a stop signal.
pub(crate) async fn serve(options: Options) -> Result<(), Error> {
    let stay = configured_stay().map_err(io::Error::other)?;
    let folder = Folder::open(options.state)?;
    let Some(_instance) = Instance::take(&folder)? else {
        return Err(Error::Running);
    };
    let mut stop = stop::requests()?;
    let listener = bind(options.port).await?;
    let site = Site::new(listener.local_addr()?.port(), None)?;
    let (webauthn, host) = webauthn(&site.origin)?;
    let devices = DeviceFile::new(folder.clone(), host);
    let log = Arc::new(Log::new(folder.clone(), MAX_PAGES));
    log.start_uploads();
    let (auth, code) = auth::Auth::new(webauthn, devices, log.clone(), options.add, clock::now())?;
    let sessions = Store::open(folder, stay, &auth.paired().unwrap_or_default());
    let app = http::App::new(site, auth, sessions);
    tokio::spawn(app.clone().follow(|| configured_stay().ok())?);
    eprintln!("Open {}", app.site.origin);
    if let Some(code) = code {
        eprintln!("Pairing code: {code}");
        eprintln!(
            "It works once, for 5 minutes. For a new one press Control-C and start again with --add."
        );
    }
    let server = tokio::spawn(accept(listener, http::router(app.clone())));
    stop.recv().await;
    server.abort();
    shutdown(&app, log).await;
    Ok(())
}

pub(super) async fn shutdown(app: &http::App, log: Arc<Log>) {
    log.stop_uploads().await;
    app.agents.stop();
    app.sessions.close();
    log.write_stopped();
}

pub(super) async fn accept(listener: TcpListener, app: Router) {
    let permits = Arc::new(Semaphore::new(16));
    let mut rate = Window::new(32, 1);
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(ACCEPT_PAUSE).await;
            continue;
        };
        let Ok(permit) = permits.clone().try_acquire_owned() else {
            continue;
        };
        if !rate.allow(clock::now()) {
            continue;
        }
        let router = app.clone();
        tokio::spawn(async move {
            let router = router.layer(Extension(Arc::new(permit)));
            serve_connection(stream, router).await;
        });
    }
}

async fn serve_connection(stream: TcpStream, router: Router) {
    let flag = StreamFlag::default();
    let router = router.layer(Extension(flag.clone()));
    let conn = connection(stream, router);
    tokio::pin!(conn);
    if timeout(Duration::from_secs(10), &mut conn).await.is_ok() {
        return;
    }
    if flag.uploading() {
        let _ = timeout(Duration::from_secs(1805), conn).await;
    } else if flag.is_marked() {
        let _ = timeout(Duration::from_secs(55), conn).await;
    }
}

async fn connection(stream: TcpStream, router: Router) {
    let _ = http1::Builder::new()
        .keep_alive(false)
        .max_headers(32)
        .max_buf_size(16384)
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(3))
        .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router))
        .await;
}

#[cfg(test)]
mod tests;

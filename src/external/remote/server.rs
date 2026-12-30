use super::{
    auth, clock,
    devices::{DeviceFile, Error},
    folder::Folder,
    http,
    log::{Log, MAX_PAGES},
    site::Site,
};
use crate::domain::remote::{DeviceName, Window};
use axum::Router;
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
use webauthn_rs::prelude::{Url, WebauthnBuilder};

async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await
}

pub(crate) struct Options {
    pub(crate) port: u16,
    /// Host name and login of Tailscale Serve. Without them the server is for localhost.
    pub(crate) serve: Option<(String, String)>,
    /// The device to make a pairing code for.
    pub(crate) add: Option<DeviceName>,
    pub(crate) state: PathBuf,
}

pub(crate) async fn serve(options: Options) -> Result<(), Error> {
    let listener = bind(options.port).await?;
    let site = Site::new(listener.local_addr()?.port(), options.serve)?;
    let url = Url::parse(&site.origin).map_err(io::Error::other)?;
    let rp = url
        .domain()
        .ok_or_else(|| io::Error::other("invalid origin"))?;
    let webauthn = WebauthnBuilder::new(rp, &url)
        .and_then(WebauthnBuilder::build)
        .map_err(io::Error::other)?;
    let folder = Folder::open(options.state)?;
    let devices = DeviceFile::new(folder.clone(), rp.into());
    let log = Log::new(folder, MAX_PAGES);
    let (auth, code) = auth::Auth::new(webauthn, devices, log, options.add, clock::now())?;
    eprintln!("Open {}", site.origin);
    if let Some(code) = code {
        eprintln!("Pairing code: {code}");
    }
    let app = http::App::new(site, auth);
    tokio::spawn(app.clone().follow_devices());
    accept(listener, http::router(app)).await?;
    Ok(())
}

async fn accept(listener: TcpListener, app: Router) -> io::Result<()> {
    let permits = Arc::new(Semaphore::new(16));
    let mut rate = Window::new(32, 1);
    loop {
        let (stream, _) = listener.accept().await?;
        let Ok(permit) = permits.clone().try_acquire_owned() else {
            continue;
        };
        if !rate.allow(clock::now()) {
            continue;
        }
        let router = app.clone();
        tokio::spawn(async move {
            let _permit = permit;
            let _ = timeout(Duration::from_secs(10), connection(stream, router)).await;
        });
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

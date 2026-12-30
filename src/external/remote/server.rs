use super::{auth, http, secret, site::Site};
use crate::domain::remote::Window;
use axum::Router;
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};
use webauthn_rs::prelude::{Url, WebauthnBuilder};

async fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await
}

pub(crate) async fn serve(port: u16, serve: Option<(String, String)>) -> io::Result<()> {
    let listener = bind(port).await?;
    let site = Site::new(listener.local_addr()?.port(), serve)?;
    let url = Url::parse(&site.origin).map_err(io::Error::other)?;
    let rp = url
        .domain()
        .ok_or_else(|| io::Error::other("invalid origin"))?;
    let webauthn = WebauthnBuilder::new(rp, &url)
        .and_then(WebauthnBuilder::build)
        .map_err(io::Error::other)?;
    let code = secret()?;
    let origin = site.origin.clone();
    let app = http::router(site, auth::Auth::new(webauthn, code.clone()));
    eprintln!("Open {origin}\nPairing code: {code}");
    accept(listener, app).await
}

async fn accept(listener: TcpListener, app: Router) -> io::Result<()> {
    let permits = Arc::new(Semaphore::new(16));
    let mut rate = Window::new(32, 1);
    loop {
        let (stream, _) = listener.accept().await?;
        let Ok(permit) = permits.clone().try_acquire_owned() else {
            continue;
        };
        if !rate.allow(Instant::now()) {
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

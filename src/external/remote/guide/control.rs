use super::{App, Folder, clock, http::Progress};
use crate::domain::remote::DeviceName;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, io, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream as Peer},
    time::timeout,
};

const SOCKET: &str = "ui";
const LIMIT: Duration = Duration::from_secs(3);
const CLOSED: &str = "Connection closed. Press Esc, then run orch remote again.";
const MAX: usize = 4096;

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    View,
    Issue(String),
    Cancel,
}

#[derive(Serialize, Deserialize)]
pub(super) struct View {
    pub(super) origin: String,
    pub(super) login: String,
    pub(super) progress: Progress,
    pub(super) remaining: u64,
    pub(super) percent: Option<u32>,
    pub(super) expired: bool,
    pub(super) activity: Vec<(crate::domain::remote::DeviceId, u64)>,
    pub(super) code: Option<String>,
}

fn answer(app: &App, request: Request) -> Result<View, String> {
    let code = match request {
        Request::Issue(name) => {
            let name: DeviceName = name.parse::<DeviceName>().map_err(|e| e.to_string())?;
            let code = app.auth.issue(name, clock::now()).map_err(|e| match e {
                super::Error::Duplicate => "That name is in use. Pick another name.".into(),
                _ => e.to_string(),
            })?;
            app.clear_progress();
            Some(code.to_string())
        }
        Request::Cancel => {
            app.auth
                .cancel_pairing()
                .map_err(|_| "Cannot close pairing. Run orch remote off.")?;
            None
        }
        Request::View => None,
    };
    Ok(View {
        origin: app.site.origin.clone(),
        login: app.site.login.clone().unwrap_or_default(),
        progress: app.progress(),
        remaining: app.auth.remaining(clock::now()),
        percent: app.auth.glance().map(|g| g.percent),
        expired: app.auth.expired(clock::now()),
        activity: app
            .sessions
            .sessions()
            .map_err(|_| "Cannot read sessions.")?
            .activity(clock::now()),
        code,
    })
}

pub(super) enum Window<'a> {
    Here(&'a App),
    Attached(Box<Client>),
}

pub(super) struct Client {
    runtime: tokio::runtime::Runtime,
    peer: RefCell<Peer>,
}

impl Window<'_> {
    pub(super) fn attach(folder: &Folder) -> io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let peer = runtime
            .block_on(async { timeout(LIMIT, Peer::connect(folder.path(SOCKET))).await? })
            .map_err(|_| {
                io::Error::other("Cannot reach the background service. Check orch remote status.")
            })?;
        Ok(Self::Attached(Box::new(Client {
            runtime,
            peer: RefCell::new(peer),
        })))
    }

    pub(super) fn ask(&self, request: Request) -> io::Result<View> {
        let peer = match self {
            Self::Here(app) => return answer(app, request).map_err(io::Error::other),
            Self::Attached(peer) => peer,
        };
        let mut socket = peer.peer.borrow_mut();
        let result = peer
            .runtime
            .block_on(async { timeout(LIMIT, query(&mut socket, &request)).await? })
            .map_err(|_| io::Error::new(io::ErrorKind::ConnectionAborted, CLOSED))?;
        result.map_err(io::Error::other)
    }
}

async fn query(peer: &mut Peer, request: &Request) -> io::Result<Result<View, String>> {
    let bytes = serde_json::to_vec(request)?;
    peer.write_all(&size(&bytes)?).await?;
    peer.write_all(&bytes).await?;
    let mut header = [0; 2];
    peer.read_exact(&mut header).await?;
    let mut body = buffer(u16::from_be_bytes(header))?;
    peer.read_exact(&mut body).await?;
    Ok(serde_json::from_slice(&body)?)
}

fn size(bytes: &[u8]) -> io::Result<[u8; 2]> {
    if bytes.len() > MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(u16::try_from(bytes.len())
        .map_err(io::Error::other)?
        .to_be_bytes())
}
fn buffer(n: u16) -> io::Result<Vec<u8>> {
    if usize::from(n) > MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(vec![0; usize::from(n)])
}

pub(in crate::external::remote) fn listen(folder: &Folder) -> io::Result<UnixListener> {
    let path = folder.path(SOCKET);
    crate::external::publish::remove_if_exists(&path)?;
    UnixListener::bind(path)
}

pub(in crate::external::remote) async fn serve(listener: UnixListener, app: App) {
    loop {
        let Ok((mut peer, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        session(&mut peer, &app).await;
        let _ = app.auth.cancel_pairing();
    }
}

async fn session(peer: &mut Peer, app: &App) {
    while let Ok(Ok(first)) = timeout(Duration::from_secs(600), peer.read_u8()).await {
        if !matches!(timeout(LIMIT, exchange(peer, app, first)).await, Ok(Ok(()))) {
            break;
        }
    }
}

async fn exchange(peer: &mut Peer, app: &App, first: u8) -> io::Result<()> {
    let mut body = buffer(u16::from_be_bytes([first, peer.read_u8().await?]))?;
    peer.read_exact(&mut body).await?;
    let request = serde_json::from_slice(&body)?;
    let bytes = serde_json::to_vec(&answer(app, request))?;
    peer.write_all(&size(&bytes)?).await?;
    peer.write_all(&bytes).await
}
pub(super) fn claim(folder: &Folder) -> io::Result<std::fs::File> {
    let lock = folder.open_or_create("window.lock")?;
    lock.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => {
            io::Error::new(io::ErrorKind::WouldBlock, "Another guide is open.")
        }
        std::fs::TryLockError::Error(error) => error,
    })?;
    Ok(lock)
}
pub(super) fn attached(folder: &Folder) -> io::Result<()> {
    let _lock = claim(folder)?;
    let mut window = Window::attach(folder)?;
    let mut ui = super::Ui::enter()?;
    let state = folder.clone();
    ui.monitor = Some(Box::new(move |ui| {
        ui.route_warning = super::super::background::warning(&state)?;
        Ok(())
    }));
    match super::running::run(&mut ui, &mut window, folder) {
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(()),
        result => result.map(drop),
    }
}

#[test]
fn maximum_frame_fits_and_larger_frames_are_refused() {
    assert_eq!(buffer(4096).unwrap().len(), MAX);
    assert!(buffer(4097).is_err());
    assert!(size(&[0; 4097]).is_err());
}

use super::*;
use std::{
    io::{Read, Write},
    os::unix::net::UnixListener,
};

#[test]
fn refused_renewal_returns_to_phone_list() {
    let home = tempfile::tempdir().unwrap();
    let folder = Folder::open(home.path().join("remote")).unwrap();
    folder.replace("health", b"Ready").unwrap();
    let socket = UnixListener::bind(folder.path("ui")).unwrap();
    let window = Window::attach(&folder).unwrap();
    let peer = refuse(socket);
    let mut panel = Panel {
        folder,
        window: Some(window),
        resume: None,
        current: Some(Pair {
            name: "Phone".parse().unwrap(),
            code: String::new(),
            start: Instant::now(),
        }),
        notice: String::new(),
    };
    let view = View {
        origin: String::new(),
        login: String::new(),
        progress: crate::external::remote::http::Progress::default(),
        remaining: 0,
        percent: Some(0),
        expired: true,
        activity: vec![],
        code: None,
    };
    let page = panel.online(&view).unwrap();
    peer.join().unwrap();
    assert!(panel.current.is_none() && page.note.contains("Name taken."));
}

fn refuse(socket: UnixListener) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (mut peer, _) = socket.accept().unwrap();
        let mut size = [0; 2];
        peer.read_exact(&mut size).unwrap();
        let mut body = vec![0; usize::from(u16::from_be_bytes(size))];
        peer.read_exact(&mut body).unwrap();
        let reply = br#"{"Err":"Name taken."}"#;
        peer.write_all(&u16::try_from(reply.len()).unwrap().to_be_bytes())
            .unwrap();
        peer.write_all(reply).unwrap();
    })
}

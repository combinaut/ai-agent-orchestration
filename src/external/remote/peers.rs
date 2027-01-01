use super::folder::Folder;
use crate::{
    domain::remote::chat::{Binding, Runtime},
    external::watch::{bind, native},
    paths::Paths,
};
use serde_json::{Value, json};
use std::{fs, io};
use uuid::Uuid;

fn directory(paths: &Paths) -> io::Result<Folder> {
    let remote = Folder::open(paths.orch.state("remote"))?;
    Folder::open(remote.path("peers"))
}

pub(crate) fn remember(paths: &Paths, id: &str) {
    if Uuid::parse_str(id).is_err() {
        return;
    }
    let Ok(dir) = directory(paths) else { return };
    let Ok(lock) = dir.open_or_create("peers.lock") else {
        return;
    };
    if !acquire(&lock) {
        return;
    }
    let dest = dir.path(&format!("{id}.json"));
    if bind::save(paths.claude.root(), &dest, Some(id), None).is_ok() {
        let _ = trim(paths, &dir);
    }
}

fn acquire(lock: &fs::File) -> bool {
    use std::time::{Duration, Instant};
    let until = Instant::now() + Duration::from_millis(100);
    loop {
        match lock.try_lock() {
            Ok(()) => return true,
            Err(fs::TryLockError::WouldBlock) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => return false,
        }
    }
}

fn trim(paths: &Paths, dir: &Folder) -> io::Result<()> {
    let mut peers = Vec::new();
    for entry in fs::read_dir(dir.path(""))? {
        let file = entry?.path();
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(id) = file.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if peer(paths, dir, id).is_none() {
            fs::remove_file(file)?;
            continue;
        }
        peers.push((file.symlink_metadata()?.modified()?, file));
    }
    keep_newest(peers)
}

fn keep_newest(mut peers: Vec<(std::time::SystemTime, std::path::PathBuf)>) -> io::Result<()> {
    peers.sort_unstable();
    for (_, path) in peers.iter().take(peers.len().saturating_sub(256)) {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub(super) fn route(paths: &Paths, b: &Binding) -> Option<Value> {
    let id = &b.session;
    Uuid::parse_str(id).ok()?;
    match b.runtime {
        Runtime::Agy => None,
        Runtime::Codex => Some(json!({"runtime":"codex","session_id":id})),
        Runtime::Claude => peer(paths, &directory(paths).ok()?, id),
    }
}

fn peer(paths: &Paths, dir: &Folder, id: &str) -> Option<Value> {
    let bytes = dir.read(&format!("{id}.json"), 65536).ok()??;
    let peer: Value = serde_json::from_slice(&bytes).ok()?;
    (peer["session_id"] == *id && peer["runtime"] != "codex" && native::live::claude(paths, &peer))
        .then_some(peer)
}

pub(super) fn send(paths: &Paths, peer: &Value, id: &str) -> bool {
    native::send_bound(paths, peer, &format!("orch inbox {id}")).is_ok()
}

#[test]
fn mailbox_discards_dead_peers() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|k| (k == "HOME").then(|| home.path().as_os_str().to_owned())).unwrap();
    let dir = directory(&paths).unwrap();
    let sessions = paths.claude.sessions();
    fs::create_dir_all(&sessions).unwrap();
    let pid = std::process::id();
    let id = "aa887766-1111-4000-8000-111111111111";
    let record = json!({"sessionId":id,"startedAt":1,"messagingSocketPath":"fake"});
    fs::write(sessions.join(format!("{pid}.json")), record.to_string()).unwrap();
    let live = json!({"pid":pid,"session_id":id,"socket":"fake","proc_start":1});
    dir.replace(&format!("{id}.json"), live.to_string().as_bytes())
        .unwrap();
    for i in 0..511 {
        let file = dir.open_or_create(&format!("{i}.json")).unwrap();
        drop(file);
    }
    trim(&paths, &dir).unwrap();
    assert_eq!(fs::read_dir(dir.path("")).unwrap().count(), 1);
    assert!(peer(&paths, &dir, id).is_some());
}

#[test]
fn mailbox_keeps_the_newest_256_peers() {
    let home = tempfile::tempdir().unwrap();
    let files = (0..512)
        .map(|i| {
            let path = home.path().join(i.to_string());
            fs::File::create(&path).unwrap();
            (
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(i),
                path,
            )
        })
        .collect();
    keep_newest(files).unwrap();
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 256);
    assert!(home.path().join("256").exists());
    assert!(!home.path().join("255").exists());
}

#[test]
fn mailbox_contended_registration_returns_while_locked() {
    let home = tempfile::tempdir().unwrap();
    let paths =
        Paths::resolve(|k| (k == "HOME").then(|| home.path().as_os_str().to_owned())).unwrap();
    let lock = directory(&paths)
        .unwrap()
        .open_or_create("peers.lock")
        .unwrap();
    lock.lock().unwrap();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        remember(&paths, "aa887766-1111-4000-8000-111111111111");
        let _ = tx.send(());
    });
    let result = rx.recv_timeout(std::time::Duration::from_secs(1));
    drop(lock);
    worker.join().unwrap();
    result.unwrap();
}

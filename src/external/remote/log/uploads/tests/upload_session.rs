use super::*;
use crate::external::remote::devices::{DeviceFile, tests::device};

fn count(log: &Log) -> i64 {
    log.mailbox(|db| db.query_row("SELECT count(*) FROM uploads", [], |r| r.get(0)))
        .unwrap()
}

#[test]
fn sign_out_removes_ready_file_preview_and_row() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let jpeg = PathBuf::from(format!("{}.jpg", path.display()));
    fs::write(&jpeg, b"preview").unwrap();
    log.mailbox(|db| db.execute("UPDATE uploads SET preview=1", []))
        .unwrap();
    log.sign_out(key(1).device).unwrap();
    assert!(!path.exists() && !jpeg.exists());
    assert_eq!(count(&log), 0);
}

#[test]
fn device_removal_expires_drafts_from_another_process() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    Log::new(log.folder.clone(), MAX_PAGES)
        .locked_out(key(1).device)
        .unwrap();
    assert!(!path.exists());
    assert_eq!(count(&log), 0);
}

#[test]
fn other_device_keeps_ready_and_active_uploads() {
    let (_home, log) = home();
    let path = ready(&log, key(2));
    let active = begin(&log, key(3));
    log.sign_out(key(1).device).unwrap();
    assert!(path.exists() && !active.cancelled());
    assert_eq!(count(&log), 1);
}

#[test]
fn read_attachment_keeps_its_expiry() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let now = clock::seconds();
    log.send(key(1).device, &message(), now, || Ok(7)).unwrap();
    log.take(&message().id, None, now).unwrap().unwrap();
    log.sign_out(key(1).device).unwrap();
    log.sweep(now + 86399, false).unwrap();
    assert!(path.exists());
    log.sweep(now + 86400, false).unwrap();
    assert!(!path.exists());
}

#[test]
fn sign_out_returns_with_a_held_writer_and_blocks_late_publication() {
    for converting in [false, true] {
        let (_home, log) = home();
        let file = begin(&log, key(1));
        let paths = [file.part(), file.path.clone(), file.jpeg()];
        let _writer = file.create().unwrap();
        if converting {
            file.close().unwrap();
            fs::write(file.jpeg(), b"preview").unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let other = log.clone();
        let job = std::thread::spawn(move || tx.send(other.sign_out(key(1).device)).unwrap());
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
            .unwrap();
        job.join().unwrap();
        assert_eq!(file.publish(), Err(Code::CONFLICT));
        assert!(paths.iter().all(|p| !p.exists()));
        assert_eq!(count(&log), 0);
    }
}

#[test]
fn sweep_retries_failed_sign_out_deletion() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    log.sign_out(key(1).device).unwrap();
    fs::remove_dir(&path).unwrap();
    fs::write(&path, b"abc").unwrap();
    log.sweep(clock::seconds(), false).unwrap();
    assert!(!path.exists());
    assert_eq!(count(&log), 0);
}

pub(super) fn pair(folder: &Folder) {
    let file = DeviceFile::new(folder.clone(), "localhost".into());
    for n in 1..=3 {
        file.add(device(n), &[]).unwrap();
    }
}

#[test]
fn removal_between_last_chunk_and_publication_rejects_the_file() {
    let (_home, log) = home();
    let file = begin(&log, key(1));
    file.create().unwrap();
    file.close().unwrap();
    let path = file.path.clone();
    DeviceFile::of_any_host(log.folder.clone())
        .remove(key(1).device)
        .unwrap();
    assert_eq!(file.publish(), Err(Code::UNAUTHORIZED));
    assert!(!path.exists());
    assert_eq!(count(&log), 0);
}

#[test]
fn periodic_sweep_retries_a_failed_partial_delete_and_spares_live_files() {
    let (_home, log) = home();
    let failed = begin(&log, key(1));
    let part = failed.part();
    fs::create_dir(&part).unwrap();
    log.sign_out(key(1).device).unwrap();
    drop(failed);
    fs::remove_dir(&part).unwrap();
    fs::write(&part, b"partial").unwrap();
    let live = begin(&log, key(2));
    live.create().unwrap();
    log.sweep(clock::seconds(), true).unwrap();
    assert!(!part.exists() && live.part().exists());
}

#[test]
fn upload_expiry_removes_the_jpeg() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let jpg = PathBuf::from(format!("{}.jpg", path.display()));
    fs::write(&jpg, b"jpeg").unwrap();
    log.mailbox(|db| db.execute("UPDATE uploads SET preview=1", []))
        .unwrap();
    log.sweep(clock::seconds() + 3600, false).unwrap();
    assert!(!jpg.exists());
}

#[test]
fn signout_cleanup_skips_files_and_previews_outside_uploads() {
    let (_home, log) = home();
    let dir = log.directory().unwrap();
    let outside = log.folder.path("other.heic");
    let jpeg = log.folder.path("other.heic.jpg");
    fs::write(&outside, b"original").unwrap();
    fs::write(&jpeg, b"preview").unwrap();
    for path in [outside.clone(), dir.join("../other.heic")] {
        let original = ready(&log, key(1));
        log.mailbox(|db| {
            db.execute(
                "UPDATE uploads SET path=?1,preview=1",
                [path.to_str().unwrap()],
            )
        })
        .unwrap();
        log.sign_out(key(1).device).unwrap();
        assert_eq!(fs::read(&outside).unwrap(), b"original");
        assert_eq!(fs::read(&jpeg).unwrap(), b"preview");
        assert_eq!(count(&log), 0);
        log.sweep(clock::seconds(), true).unwrap();
        assert!(!original.exists());
    }
}

#[test]
fn waiting_attachment_expires_at_the_message_deadline() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let now = clock::seconds();
    log.send(key(1).device, &message(), now, || Ok(7)).unwrap();
    assert_eq!(log.waiting(now + 86399).unwrap().len(), 1);
    assert!(path.exists());
    assert!(
        log.take(&message().id, None, now + 86400)
            .unwrap()
            .is_none()
    );
    assert!(!path.exists());
}

#[test]
fn sign_out_cancels_a_waiting_attachment() {
    let (_home, log) = home();
    let path = ready(&log, key(1));
    let now = clock::seconds();
    log.send(key(1).device, &message(), now, || Ok(7)).unwrap();
    log.sign_out(key(1).device).unwrap();
    assert!(log.take(&message().id, None, now).unwrap().is_none());
    assert!(!path.exists());
}

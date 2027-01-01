use super::{Duration, MIB, Transfer};
use std::{fs, io, os::unix::fs::PermissionsExt, sync::Mutex, time::Instant};
use subprocess::{Exec, Redirection};

static CONVERTER: Mutex<()> = Mutex::new(());

pub(super) fn make(file: &Transfer, live: impl Fn() -> bool) -> bool {
    let Ok(_permit) = CONVERTER.try_lock() else {
        return false;
    };
    let jpeg = file.jpeg();
    if convert(file, live).is_ok_and(|ok| ok)
        && jpeg.metadata().is_ok_and(|m| valid_size(m.len()))
        && fs::set_permissions(&jpeg, fs::Permissions::from_mode(0o600)).is_ok()
    {
        return true;
    }
    let _ = fs::remove_file(jpeg);
    false
}

fn convert(file: &Transfer, live: impl Fn() -> bool) -> io::Result<bool> {
    let start = Instant::now();
    let job = Exec::cmd("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-Z", "1600"])
        .arg(&file.path)
        .arg("--out")
        .arg(file.jpeg())
        .stdin(Redirection::Null)
        .stdout(Redirection::Null)
        .stderr(Redirection::Null)
        .start()?;
    while in_time(start.elapsed()) && live() {
        match job.wait_timeout(Duration::from_millis(100)) {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => (),
            Err(_) => break,
        }
    }
    let _ = job.kill();
    let _ = job.wait();
    Ok(false)
}

#[cfg(test)]
fn fixture() -> (tempfile::TempDir, Transfer) {
    use crate::domain::remote::DeviceId;
    use crate::external::remote::{
        folder::Folder,
        log::{Log, MAX_PAGES, uploads::*},
    };
    use std::sync::Arc;
    let home = tempfile::tempdir().unwrap();
    let log = Arc::new(Log::new(
        Folder::open(home.path().join("remote")).unwrap(),
        MAX_PAGES,
    ));
    let key = Key {
        device: DeviceId::from_random([1; 16]),
        draft: "draft".into(),
        item: "file".into(),
    };
    let start = log
        .start(key, Operation::Upload("a.HEIC".into(), 1000))
        .unwrap();
    let Start::Write(file) = start else { panic!() };
    (home, file)
}
#[test]
fn upload_heic_has_a_private_jpeg_and_skips_a_busy_converter() {
    let (_home, file) = fixture();
    assert!(file.preview);
    let output = std::process::Command::new("/usr/bin/sips")
        .args([
            "-s",
            "format",
            "heic",
            "web/remote/public/h180.png",
            "--out",
        ])
        .arg(&file.path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let busy = CONVERTER.lock().unwrap();
    assert!(!make(&file, || true));
    drop(busy);
    assert!(make(&file, || true));
    let jpeg = file.jpeg();
    assert_eq!(jpeg.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    assert!(fs::read(jpeg).unwrap().starts_with(&[0xff, 0xd8]));
}

fn in_time(elapsed: Duration) -> bool {
    elapsed < Duration::from_secs(15)
}
fn valid_size(bytes: u64) -> bool {
    (1..=2 * MIB).contains(&bytes)
}

#[test]
fn upload_preview_deadline_and_size() {
    for (seconds, ok) in [(14, true), (15, false), (30, false)] {
        assert_eq!(in_time(Duration::from_secs(seconds)), ok);
    }
    for (size, ok) in [
        (0, false),
        (1, true),
        (2 * MIB, true),
        (2 * MIB + 1, false),
        (4 * MIB, false),
    ] {
        assert_eq!(valid_size(size), ok);
    }
}

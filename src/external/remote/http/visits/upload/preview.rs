use super::{Duration, MIB, Transfer};
use std::{
    fs,
    io::{self, Read, Seek},
    os::unix::fs::PermissionsExt,
    sync::Mutex,
    time::Instant,
};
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
    let mut info = tempfile::tempfile()?;
    let probe = Exec::cmd("/usr/bin/sips")
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(&file.path)
        .stdout(info.try_clone()?);
    if !run(probe, start, &live)? {
        return Ok(false);
    }
    info.rewind()?;
    let mut output = String::new();
    info.take(8192).read_to_string(&mut output)?;
    let Some(edge) = edge(&output) else {
        return Ok(false);
    };
    let mut job = Exec::cmd("/usr/bin/sips").args(["-s", "format", "jpeg"]);
    if edge > 1600 {
        job = job.args(["-Z", "1600"]);
    }
    run(
        job.arg(&file.path)
            .arg("--out")
            .arg(file.jpeg())
            .stdout(Redirection::Null),
        start,
        &live,
    )
}

fn edge(output: &str) -> Option<u64> {
    let value = |field: &str| {
        output
            .lines()
            .find_map(|line| line.trim().strip_prefix(field))?
            .trim()
            .parse::<u64>()
            .ok()
    };
    let width = value("pixelWidth:")?;
    let height = value("pixelHeight:")?;
    (1..=16_000_000)
        .contains(&width.checked_mul(height)?)
        .then_some(width.max(height))
}

fn run(job: Exec, start: Instant, live: &impl Fn() -> bool) -> io::Result<bool> {
    if !in_time(start.elapsed()) || !live() {
        return Ok(false);
    }
    let job = job
        .stdin(Redirection::Null)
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
    let info = std::process::Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth"])
        .arg(&jpeg)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("pixelWidth: 180"));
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

#[test]
fn upload_skips_large_pixel_counts() {
    let (_home, file) = fixture();
    let result = std::process::Command::new("/usr/bin/sips")
        .args(["-Z", "4100", "web/remote/public/h180.png", "--out"])
        .arg(&file.path)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(!convert(&file, || true).unwrap());
    assert!(file.path.exists() && !file.jpeg().exists());
}

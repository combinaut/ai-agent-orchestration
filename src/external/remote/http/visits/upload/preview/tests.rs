use super::*;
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
    assert!(make(&file, || true).is_none());
    drop(busy);
    assert!(make(&file, || true).unwrap().starts_with(&[255, 216, 255]));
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
    assert!(!convert(&file, Instant::now(), &|| true).unwrap());
    assert!(file.path.exists() && !file.jpeg().exists());
}

#[test]
fn upload_pdf_first_page() {
    let (_home, mut file) = fixture();
    file.path.set_extension("pdf");
    let result = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "pdf", "web/remote/public/h180.png", "--out"])
        .arg(&file.path)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(convert(&file, Instant::now(), &|| true).unwrap());
    assert!(fs::read(file.jpeg()).unwrap().starts_with(&[255, 216, 255]));
}

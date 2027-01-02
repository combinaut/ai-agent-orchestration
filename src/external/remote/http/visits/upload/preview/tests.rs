mod sharp;
use super::*;
use crate::domain::remote::message::MIB;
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
    cancel_converter(&file);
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

fn cancel_converter(file: &Transfer) {
    let checks = std::cell::Cell::new(0);
    assert!(
        make(file, || {
            checks.set(checks.get() + 1);
            checks.get() == 1
        })
        .is_none()
    );
    assert!(!file.jpeg().exists());
    assert_eq!(checks.get(), 2);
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
fn phone_photo_sizes() {
    for format in ["jpeg", "heic", "heif"] {
        check_sizes(format);
    }
}

fn check_sizes(format: &str) {
    for (w, h, ok) in [
        (5712, 4284, true),
        (8064, 6048, true),
        (8192, 6144, false),
        (10000, 5000, true),
        (10000, 5001, false),
    ] {
        let info = format!("format: {format}\npixelWidth: {w}\npixelHeight: {h}");
        assert_eq!(dimensions(&info, View::Upload).is_some(), ok, "{info}");
    }
}

#[test]
fn upload_skips_large_pixel_counts() {
    let (_home, mut file) = fixture();
    file.path.set_extension("png");
    let result = std::process::Command::new("/usr/bin/sips")
        .args(["-Z", "4100", "web/remote/public/h180.png", "--out"])
        .arg(&file.path)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(
        convert(
            &file.path,
            &file.jpeg(),
            View::Upload,
            Instant::now(),
            &|| true
        )
        .unwrap()
        .is_none()
    );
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
    assert!(
        convert(
            &file.path,
            &file.jpeg(),
            View::Upload,
            Instant::now(),
            &|| true
        )
        .unwrap()
        .is_some()
    );
    assert!(fs::read(file.jpeg()).unwrap().starts_with(&[255, 216, 255]));
    let info = std::process::Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth"])
        .arg(file.jpeg())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&info.stdout).contains("pixelWidth: 1600"));
}

#[test]
fn sent_pixels_and_bytes() {
    for (format, max) in [
        ("png", 24_000_000),
        ("jpeg", 50_000_000),
        ("heic", 50_000_000),
    ] {
        pixels(format, max);
    }
    for (view, limit, side) in [(View::Small, 192 * 1024, 704), (View::Large, 2 * MIB, 1600)] {
        sizes(view, limit, side);
    }
}

fn pixels(format: &str, max: u32) {
    for pixels in [max, max + 1, 2 * max] {
        let info = format!("format: {format}\npixelWidth: {pixels}\npixelHeight: 1");
        assert_eq!(dimensions(&info, View::Small).is_some(), pixels == max);
    }
}

fn sizes(view: View, limit: u64, side: u32) {
    for n in [limit, limit + 1, 2 * limit] {
        assert_eq!(view.fits(n), n == limit);
    }
    for n in [side, side + 1, side * 2] {
        assert_eq!(view.resize(f64::from(n)), n > side);
    }
}

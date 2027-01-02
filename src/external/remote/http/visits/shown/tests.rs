use super::*;
use crate::domain::remote::chat::sent::{Attachment, SOURCE_BYTES};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    time::SystemTime,
};

fn attachment(p: &std::path::Path, bytes: &[u8]) -> Attachment {
    serde_json::from_value(
        json!({"path":p,"size":bytes.len(),"content_sha256":hex::encode(Sha256::digest(bytes))}),
    )
    .unwrap()
}

#[test]
fn snapshot_checks_digest_and_preserves_private_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    let link = dir.path().join("b");
    symlink(&path, &link).unwrap();
    let file = attachment(&link, b"abc");
    assert!(snapshot(&file, None).is_none());
    fs::write(&path, b"xyz").unwrap();
    assert!(snapshot(&file, None).is_none());
    fs::write(&path, b"abc").unwrap();
    let private = snapshot(&file, None).unwrap();
    fs::write(&path, b"new").unwrap();
    assert_eq!(fs::read(private.path()).unwrap(), b"abc");
    assert_eq!(
        private.as_file().metadata().unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn no_hash_requires_size_age_and_plain_final_component() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("picture");
    fs::write(&path, b"abc").unwrap();
    let mut file = attachment(&path, b"abc");
    file.content_sha256 = None;
    let now = Some(SystemTime::now());
    assert!(snapshot(&file, now).is_some());
    assert!(snapshot(&file, None).is_none());
    assert!(snapshot(&file, Some(SystemTime::UNIX_EPOCH)).is_none());
    file.size = Some(4);
    assert!(snapshot(&file, now).is_none());
    file.size = Some(3);
    file.path = dir.path().join("link");
    symlink(path, &file.path).unwrap();
    assert!(snapshot(&file, now).is_none());
}

#[test]
fn fifo_and_oversize_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    assert!(snapshot(&attachment(&path, b"a"), None).is_none());
    let path = dir.path().join("big");
    let f = fs::File::create(&path).unwrap();
    let mut file = attachment(&path, b"a");
    file.content_sha256 = None;
    for n in [20 * MIB, 20 * MIB + 1, 40 * MIB] {
        f.set_len(n).unwrap();
        file.size = Some(n);
        assert_eq!(
            snapshot(&file, Some(SystemTime::now())).is_some(),
            n == SOURCE_BYTES
        );
    }
}

#[test]
fn per_device_minute() {
    let mut rates = Rates::default();
    let device = DeviceId::from_random([1; 16]);
    for i in 0..240 {
        assert_eq!(rates.allow(device, Duration::ZERO), i < 120);
    }
    assert!(rates.allow(DeviceId::from_random([2; 16]), Duration::ZERO));
    assert!(rates.allow(device, Duration::from_secs(60)));
}

#[test]
fn total_deadline_includes_wait() {
    for secs in [7, 8, 16] {
        assert_eq!(live(Duration::from_secs(secs)), secs < 8);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn fake_png_and_svg_never_render() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    for bytes in [
        "plain text",
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"></svg>"#,
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(render(&path, Instant::now()).is_none());
    }
}

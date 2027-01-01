use super::*;
#[test]
fn upload_time_is_bounded_with_and_without_progress() {
    for (idle, elapsed, expected) in [
        (29, 1799, false),
        (30, 30, true),
        (60, 60, true),
        (1, 1800, true),
        (0, 3600, true),
    ] {
        assert_eq!(
            expired(Duration::from_secs(idle), Duration::from_secs(elapsed)),
            expected
        );
    }
}

#[test]
fn upload_disk_rechecks_and_write_errors() {
    for n in 1..=256 {
        assert_eq!(check_disk((n - 1) * 65536, n * 65536), n == 128 || n == 256);
    }
    let mut full = &mut [0u8; 3][..];
    assert_eq!(
        write_chunk(&mut full, b"abcdef"),
        Err(Code::INSUFFICIENT_STORAGE)
    );
}

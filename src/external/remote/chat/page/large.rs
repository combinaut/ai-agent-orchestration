use std::{fs::File, os::unix::fs::FileExt};

const MAX_SCAN: usize = 6 * 1024 * 1024;

pub(super) fn preceding(file: &File, end: u64) -> Option<u64> {
    let mut scratch = vec![0; 64 * 1024];
    scan(end, &mut scratch, |bytes, at| {
        file.read_exact_at(bytes, at).is_ok()
    })
}

fn scan(
    mut end: u64,
    scratch: &mut [u8],
    mut read: impl FnMut(&mut [u8], u64) -> bool,
) -> Option<u64> {
    let mut remaining = MAX_SCAN;
    while end > 0 && remaining > 0 {
        let count = scratch.len().min(remaining).min(usize::try_from(end).ok()?);
        end -= count as u64;
        remaining -= count;
        let block = &mut scratch[..count];
        if !read(block, end) {
            return None;
        }
        if let Some(pos) = block.iter().rposition(|b| *b == b'\n') {
            return Some(end + pos as u64 + 1);
        }
    }
    None
}

#[test]
fn an_unbroken_record_stops_at_the_scan_budget() {
    let mut total = 0;
    let mut scratch = vec![0; 64 * 1024];
    let offset = scan(16 * 1024 * 1024, &mut scratch, |bytes, _| {
        total += bytes.len();
        true
    });
    assert_eq!(offset, None);
    assert_eq!(total, 6 * 1024 * 1024);
}

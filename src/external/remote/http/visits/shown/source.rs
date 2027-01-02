use crate::domain::remote::chat::sent::{Attachment, SOURCE_BYTES};
use rustix::fs::{Mode, OFlags, open};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    time::SystemTime,
};
use tempfile::NamedTempFile;

pub(super) fn snapshot(file: &Attachment, sent: Option<SystemTime>) -> Option<NamedTempFile> {
    let mut flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
    if file.content_sha256.is_none() {
        flags |= OFlags::NOFOLLOW;
    }
    let mut input = File::from(open(&file.path, flags, Mode::empty()).ok()?);
    let meta = input.metadata().ok()?;
    if !meta.is_file() || !(1..=SOURCE_BYTES).contains(&meta.len()) {
        return None;
    }
    let (copy, hash) = copy_bytes(&mut input, meta.len())?;
    let after = input.metadata().ok()?;
    if after.len() != meta.len() {
        return None;
    }
    let valid = match &file.content_sha256 {
        Some(expected) => hex::encode(hash.finalize()).eq_ignore_ascii_case(expected),
        None => {
            file.size == Some(meta.len())
                && after.modified().ok()? == meta.modified().ok()?
                && meta.modified().ok()? <= sent?
        }
    };
    valid.then_some(copy)
}

fn copy_bytes(input: &mut File, mut left: u64) -> Option<(NamedTempFile, Sha256)> {
    let mut copy = NamedTempFile::new().ok()?;
    let mut hash = Sha256::new();
    let mut buf = [0; 16384];

    while left > 0 {
        let n = usize::try_from(left.min(buf.len() as u64)).ok()?;
        input.read_exact(&mut buf[..n]).ok()?;
        copy.write_all(&buf[..n]).ok()?;
        hash.update(&buf[..n]);
        left -= n as u64;
    }
    Some((copy, hash))
}

use rustix::fs::OFlags;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::time::SystemTime;

pub(super) fn read_regular(
    path: &Path,
    limit: u64,
    flags: OFlags,
) -> std::io::Result<(Vec<u8>, SystemTime)> {
    let invalid = ErrorKind::InvalidData;
    if !path.metadata()?.is_file() {
        return Err(invalid.into());
    }
    let file = File::from(rustix::fs::open(
        path,
        flags | OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?);
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > limit {
        return Err(invalid.into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid.into());
    }
    Ok((bytes, meta.modified()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonregular_files_are_rejected_before_reading() {
        let error = read_regular(Path::new("/dev/null"), 256, OFlags::empty()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }
}

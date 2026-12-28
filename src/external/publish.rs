use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};
pub(crate) fn read(path: &Path) -> io::Result<String> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::other("expected regular file"));
    }
    let mut data = String::new();
    fs::File::open(path)?
        .take(1_048_577)
        .read_to_string(&mut data)?;
    if data.len() > 1_048_576 {
        return Err(io::Error::other("file exceeds 1 MiB"));
    }
    Ok(data)
}
pub(crate) fn optional(path: &Path) -> io::Result<String> {
    match read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}
pub(crate) fn stage(path: &Path, text: &str) -> io::Result<tempfile::NamedTempFile> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing directory"))?;
    fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    Ok(file)
}
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    stage(path, text)?.persist(path)?;
    Ok(())
}

pub(crate) fn replace_synced(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

pub(crate) fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

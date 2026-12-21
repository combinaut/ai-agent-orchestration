use crate::domain::setup::pr_tabs::Registration;
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

pub(crate) fn register(plan: &Registration) -> io::Result<()> {
    let mut manifest = serde_json::to_vec_pretty(&plan.contents)?;
    manifest.push(b'\n');
    write(&plan.launcher, plan.script.as_bytes(), 0o755)?;
    write(&plan.manifest, &manifest, 0o644)
}

fn write(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("installation destination has no parent"))?;
    fs::create_dir_all(dir)?;
    let permissions = fs::Permissions::from_mode(mode);
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        let file = fs::File::open(path)?;
        let mut existing = Vec::new();
        (&file)
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut existing)?;
        if existing == bytes {
            return file.set_permissions(permissions);
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().set_permissions(permissions)?;
    file.persist(path)?;
    Ok(())
}

use super::{Release, UNKNOWN, identity, release, run};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};
use subprocess::Exec;

mod backup;
pub(crate) use backup::remove_backups;

pub(super) fn swap(
    exe: &Path,
    release: &Release,
    original: &str,
    progress: &impl Fn(&str),
) -> io::Result<()> {
    let bytes = release::verified(release)?;
    if exe.metadata()?.len() == bytes.len() as u64 && fs::read(exe)? == bytes {
        return Ok(());
    }
    let parent = exe.parent().ok_or_else(|| io::Error::other(UNKNOWN))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))?;
    temp.as_file().sync_all()?;
    if identity()? != original {
        return Err(io::Error::other("Installation changed while downloading."));
    }
    let (backup, managed) = backup::reserve(exe)?;
    drop(temp.persist(exe)?);
    if let Err(e) = verify(exe, release) {
        backup
            .restore(exe)
            .map_err(|rollback| io::Error::other(format!("{e}. Rollback failed: {rollback}")))?;
        return Err(io::Error::other(format!("{e}. Restored previous orch.")));
    }
    if !managed {
        progress(&format!(
            "Backed up existing {} to {}",
            exe.display(),
            backup.path.display()
        ));
    }
    backup::mark_installed(exe)
}

pub(super) fn verify(exe: &Path, release: &Release) -> io::Result<()> {
    let version = run(Exec::cmd(exe).arg("--version"), 5, "orch --version")?;
    if String::from_utf8_lossy(&version).trim() != format!("orch {}", release.version()) {
        return Err(io::Error::other("Installed version differs from release"));
    }
    Ok(())
}

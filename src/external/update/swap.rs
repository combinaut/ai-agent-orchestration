use super::{Release, UNKNOWN, identity, release, run};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use subprocess::Exec;

fn reserve_backup(exe: &Path) -> io::Result<PathBuf> {
    let base = exe.with_extension("previous");
    let stem = base.file_name().unwrap_or_default().to_string_lossy();
    for index in 0u32..1000 {
        let path = if index == 0 {
            base.clone()
        } else {
            base.with_file_name(format!("{stem}.{index}"))
        };
        match fs::hard_link(exe, &path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "Could not reserve a backup path for orch.",
    ))
}

pub(super) fn swap(exe: &Path, release: &Release, original: &str) -> io::Result<()> {
    let bytes = release::verified(release)?;
    let parent = exe.parent().ok_or_else(|| io::Error::other(UNKNOWN))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&bytes)?;
    temp.as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))?;
    temp.as_file().sync_all()?;
    if identity()? != original {
        return Err(io::Error::other("Installation changed while downloading."));
    }
    let backup = reserve_backup(exe)?;
    drop(temp.persist(exe)?);
    if let Err(e) = verify(exe, release) {
        fs::rename(&backup, exe)
            .map_err(|rollback| io::Error::other(format!("{e}. Rollback failed: {rollback}")))?;
        return Err(io::Error::other(format!("{e}. Restored previous orch.")));
    }
    Ok(())
}

pub(super) fn verify(exe: &Path, release: &Release) -> io::Result<()> {
    let version = run(Exec::cmd(exe).arg("--version"), 5, "orch --version")?;
    if String::from_utf8_lossy(&version).trim() != format!("orch {}", release.version()) {
        return Err(io::Error::other("Installed version differs from release"));
    }
    Ok(())
}

use std::{io, os::unix::fs::MetadataExt, path::Path};

#[cfg(target_os = "macos")]
const ROOTS: &[&str] = &["/Volumes"];
#[cfg(target_os = "linux")]
const ROOTS: &[&str] = &["/mnt", "/media", "/run/media"];
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const ROOTS: &[&str] = &[];

pub(super) fn offline(path: &Path) -> io::Result<bool> {
    let Some(root) = ROOTS.iter().find(|root| path.starts_with(root)) else {
        return Ok(false);
    };
    let mut parent = path;
    while !parent.try_exists()? {
        let Some(next) = parent.parent() else {
            return Ok(true);
        };
        parent = next;
    }
    while parent.starts_with(root) {
        let Some(next) = parent.parent() else {
            break;
        };
        if mount_id(parent)? != mount_id(next)? {
            return Ok(false);
        }
        parent = next;
    }
    Ok(true)
}

fn mount_id(path: &Path) -> io::Result<u64> {
    #[cfg(target_os = "linux")]
    {
        use rustix::fs::{AtFlags, CWD, StatxFlags, statx};
        if let Ok(info) = statx(CWD, path, AtFlags::empty(), StatxFlags::MNT_ID)
            && info.stx_mask & StatxFlags::MNT_ID.bits() != 0
        {
            return Ok(info.stx_mnt_id);
        }
    }
    Ok(path.metadata()?.dev())
}

#[test]
fn missing_drive_and_ordinary_folder() {
    for root in ROOTS {
        let drive = Path::new(root).join("orch-test-disconnected-drive/repo");
        assert!(offline(&drive).unwrap());
    }
    assert!(!offline(Path::new("/tmp/missing/parent/repo")).unwrap());
}

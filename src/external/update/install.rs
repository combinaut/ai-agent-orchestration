use super::{Installation, Method, Release, brew, swap};
use std::{io, path::PathBuf};

pub(super) fn install_release(
    install: &Installation,
    release: &Release,
    original: &str,
    progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    match install.kind {
        Method::Direct => {
            progress("Getting and verifying the release...");
            swap(&install.exe, release, original, progress)
        }
        Method::Brew => {
            progress("Running brew upgrade orch...");
            replace(|| brew::upgrade(install, release), progress)
        }
    }
}

#[cfg(feature = "remote")]
pub(super) use super::phone::replace;

#[cfg(not(feature = "remote"))]
pub(super) fn replace(
    install: impl FnOnce() -> io::Result<PathBuf>,
    _progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    install()
}

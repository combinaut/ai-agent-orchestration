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
            let launcher = install
                .root
                .as_ref()
                .map_or_else(|| install.exe.clone(), |root| root.join("bin/orch"));
            replace(&launcher, || brew::upgrade(install, release), progress)
        }
    }
}

#[cfg(feature = "remote")]
pub(super) use super::phone::replace;

#[cfg(not(feature = "remote"))]
pub(super) fn replace(
    _launcher: &std::path::Path,
    install: impl FnOnce() -> io::Result<PathBuf>,
    _progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    install()
}

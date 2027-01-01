pub(crate) mod advisor;
mod brew;
mod cache;
mod installed;
pub(crate) mod job;
mod locks;
mod notify;
mod offer;
mod progress;
mod release;
pub(crate) mod state;
mod swap;
pub(crate) use swap::remove_backups;
mod tap;
use crate::{
    domain::update::{Method, Release, asset, method},
    external::{settings, setup::child::capture_command},
    paths::Paths,
};
use std::{
    env, fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Duration,
};
use subprocess::{Exec, Redirection};
use swap::{swap, verify};

pub(crate) const CURRENT: &str = "Orchestrator is up to date.";
const UNKNOWN: &str = "Unknown orch installation. Use Homebrew or get.sh. Nothing changed.";
const CHECK_SECONDS: u64 = 10;
const CHECK_INTERVAL: f64 = 900.;
pub(crate) use offer::Offer;

fn run(cmd: Exec, seconds: u64, label: &str) -> io::Result<Vec<u8>> {
    let out = capture_command(cmd.stdin(Redirection::Null), Duration::from_secs(seconds))
        .map_err(|e| io::Error::other(format!("{label}: {e}")))?;
    if !out.status.success() {
        let mut message = format!("{label} failed ({})", out.status);
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !stderr.trim().is_empty() {
            message.push_str(": ");
            message.extend(stderr.trim().chars().take(500));
        }
        return Err(io::Error::other(message));
    }
    Ok(out.stdout)
}

pub(super) fn prefix(exe: &Path) -> Option<PathBuf> {
    let root = exe.ancestors().find(|p| p.ends_with("Cellar"))?.parent()?;
    Some(root.to_owned())
}

pub(crate) fn identity() -> io::Result<String> {
    let exe = env::current_exe()?.canonicalize()?;
    let m = exe.metadata()?;
    if let Some(link) = prefix(&exe).map(|root| root.join("bin/orch"))
        && link.exists()
        && link.canonicalize()? != exe
    {
        return Err(io::Error::other(
            "Homebrew installation changed. Reopen the popup.",
        ));
    }
    let settings = settings::resolved().map_err(io::Error::other)?;
    Ok(format!(
        "{}:{}:{}:{}",
        m.dev(),
        m.ino(),
        exe.display(),
        settings["ORCH_REPO_PATH"]
    ))
}

struct Installation {
    kind: Method,
    exe: PathBuf,
    root: Option<PathBuf>,
}

fn installation() -> io::Result<Installation> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let exe = env::current_exe()?.canonicalize()?;
    let home = paths.claude.home().canonicalize()?;
    let root = prefix(&exe)
        .or_else(|| env::var_os("HOMEBREW_PREFIX").and_then(|p| fs::canonicalize(p).ok()))
        .or_else(|| {
            which::which("brew")
                .ok()?
                .parent()?
                .parent()?
                .canonicalize()
                .ok()
                .filter(|p| exe == p.join("bin/orch"))
        })
        .or_else(|| {
            ["/opt/homebrew", "/usr/local", "/home/linuxbrew/.linuxbrew"]
                .into_iter()
                .map(PathBuf::from)
                .find(|p| exe.starts_with(p) && p.join("bin/brew").is_file())
        });
    let kind = method(&exe, &home, root.as_deref()).ok_or_else(|| io::Error::other(UNKNOWN))?;
    Ok(Installation { kind, exe, root })
}

pub(crate) fn is_homebrew() -> bool {
    installation().is_ok_and(|install| matches!(install.kind, Method::Brew))
}

pub(crate) fn check() -> io::Result<Offer> {
    asset(env::consts::OS, env::consts::ARCH)?;
    let _lock = locks::check(&locks::folder()?)?;
    installation()?.offer(CHECK_SECONDS, false)
}

pub(crate) fn doctor_offer() -> Option<io::Result<Offer>> {
    let install = installation().ok()?;
    let offer = locks::folder()
        .and_then(|dir| locks::check(&dir))
        .and_then(|_lock| install.release_offer(CHECK_SECONDS, false));
    Some(offer)
}

fn finish_refresh(binary: &Path, tag: &str, progress: impl Fn(&str)) -> io::Result<()> {
    progress::refresh(binary, progress).map_err(|err| {
        io::Error::new(
            err.kind(),
            format!("Updated binary to {tag}, but {err}. Run orch setup to finish."),
        )
    })
}

pub(crate) fn apply(
    expected: Option<(&str, &str)>,
    progress: impl Fn(&str),
) -> io::Result<Option<(Release, PathBuf)>> {
    asset(env::consts::OS, env::consts::ARCH)?;
    let install = installation()?;
    let locks = locks::folder()?;
    let _apply = locks::apply(&locks)?;
    let _check = locks::wait_for_check(&locks)?;
    let pending = locks.join("update.refresh");
    let original = identity()?;
    let offer = install.offer(CHECK_SECONDS, true)?;
    let Some(release) = offer.release else {
        progress(offer.notice.as_deref().unwrap_or(CURRENT));
        return Ok(None);
    };
    if let Some(notice) = offer.notice {
        progress(&notice);
    }
    if identity()? != original
        || expected.is_some_and(|(tag, id)| tag != release.tag_name || id != original)
    {
        return Err(io::Error::other(
            "Installation or release changed. Reopen and check again.",
        ));
    }
    crate::external::publish::write(&pending, &format!("v{}", release.version()))?;
    if release.version() == crate::domain::update::CURRENT {
        return complete(install.exe, release, &pending, progress);
    }
    let binary = install_release(install, &release, &original, &progress)?;
    complete(binary, release, &pending, progress)
}

fn complete(
    binary: PathBuf,
    release: Release,
    pending: &Path,
    progress: impl Fn(&str),
) -> io::Result<Option<(Release, PathBuf)>> {
    finish_refresh(&binary, &release.tag_name, progress)?;
    #[cfg(feature = "remote")]
    progress::restart_remote(&binary)?;
    if pending.exists() {
        fs::remove_file(pending)?;
    }
    Ok(Some((release, binary)))
}

fn install_release(
    install: Installation,
    release: &Release,
    original: &str,
    progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    match install.kind {
        Method::Direct => {
            progress("Getting and verifying the release...");
            swap(&install.exe, release, original, progress)?;
            Ok(install.exe)
        }
        Method::Brew => {
            progress("Running brew upgrade orch...");
            brew::upgrade(&install, release)
        }
    }
}

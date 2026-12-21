pub(crate) mod advisor;
pub(crate) mod job;
mod notify;
mod progress;
mod release;
pub(crate) mod state;
use crate::{
    domain::update::{Method, Release, method},
    external::{settings, setup::child::capture_command},
    paths::Paths,
};
use std::{
    env,
    fs::{self, File},
    io::{self, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};
use subprocess::{Exec, Redirection};

pub(crate) const CURRENT: &str = "Orchestrator is up to date.";
const UNKNOWN: &str = "Unknown orch installation. Use Homebrew or get.sh. Nothing changed.";

fn run(cmd: Exec, seconds: u64, label: &str) -> io::Result<Vec<u8>> {
    let out = capture_command(cmd.stdin(Redirection::Null), Duration::from_secs(seconds))
        .map_err(|e| io::Error::other(format!("{label}: {e}")))?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "{label} failed ({}): {:.500}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(out.stdout)
}

fn prefix(exe: &Path) -> Option<PathBuf> {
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

fn installation() -> io::Result<(Method, PathBuf)> {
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
    Ok((kind, exe))
}

fn lock() -> io::Result<File> {
    let paths = Paths::from_env().map_err(io::Error::other)?;
    let dir = paths.orch.root().join("state");
    fs::create_dir_all(&dir)?;
    let file = File::options()
        .create(true)
        .append(true)
        .open(dir.join("update.lock"))?;
    file.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => io::Error::other("An update is already running."),
        fs::TryLockError::Error(err) => err,
    })?;
    Ok(file)
}

pub(crate) fn check(seconds: u64) -> io::Result<Option<Release>> {
    installation()?;
    let _lock = lock()?;
    release::latest(seconds)
}

fn swap(exe: &Path, release: &Release, original: &str) -> io::Result<()> {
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
    let backup = exe.with_extension("previous");
    let stage = tempfile::tempdir_in(parent)?;
    let link = stage.path().join("previous");
    fs::hard_link(exe, &link)?;
    fs::rename(link, &backup)?;
    drop(temp.persist(exe)?);
    if let Err(e) = verify(exe, release) {
        fs::rename(&backup, exe)
            .map_err(|rollback| io::Error::other(format!("{e}. Rollback failed: {rollback}")))?;
        return Err(io::Error::other(format!("{e}. Restored previous orch.")));
    }
    Ok(())
}

fn verify(exe: &Path, release: &Release) -> io::Result<()> {
    let version = run(Exec::cmd(exe).arg("--version"), 5, "orch --version")?;
    if String::from_utf8_lossy(&version).trim() != format!("orch {}", release.version()) {
        return Err(io::Error::other("Installed version differs from release"));
    }
    Ok(())
}

pub(crate) fn apply(
    expected: Option<(&str, &str)>,
    progress: impl Fn(&str),
) -> io::Result<Option<(Release, PathBuf)>> {
    let (kind, exe) = installation()?;
    let _lock = lock()?;
    let original = identity()?;
    let Some(release) = release::latest(10)? else {
        return Ok(None);
    };
    if identity()? != original
        || expected.is_some_and(|(tag, id)| tag != release.tag_name || id != original)
    {
        return Err(io::Error::other(
            "Installation or release changed. Reopen and check again.",
        ));
    }
    let binary = match kind {
        Method::Direct => {
            progress("Getting and verifying the release...");
            swap(&exe, &release, &original)?;
            exe
        }
        Method::Brew => {
            progress("Running brew upgrade orch...");
            upgrade(exe, &release)?
        }
    };
    progress("Refreshing skills and hooks...");
    progress::refresh(&binary, progress)?;
    Ok(Some((release, binary)))
}

fn upgrade(exe: PathBuf, release: &Release) -> io::Result<PathBuf> {
    let root = prefix(&exe);
    run(
        Exec::cmd("brew").args(["upgrade", "orch"]),
        300,
        "brew upgrade orch",
    )?;
    let binary = root.map_or(exe, |p| p.join("bin/orch"));
    verify(&binary, release)?;
    Ok(binary)
}

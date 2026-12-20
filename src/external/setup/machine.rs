use super::{Error, Path, PathBuf, child, env, fs, variable};
use rustix::process::{Pid, test_kill_process};

mod herdr;
mod sidebar;
mod watcher_services;

pub(super) use herdr::integration;
#[cfg(test)]
pub(super) use sidebar::sidebar;
pub(super) use watcher_services::services;

fn succeeds(tool: &str, args: &[&str]) -> Result<bool, Error> {
    Ok(child::run(tool, |command| command.args(args))?
        .exit_status
        .success())
}

pub(super) fn lock(path: &Path) -> Result<Option<u32>, Error> {
    if !path.is_symlink() {
        if path.try_exists()? {
            return Err(Error::Refused(format!("cannot take {}", path.display())));
        }
        return Ok(None);
    }
    let target = fs::read_link(path)?;
    let Some(pid) = target
        .to_string_lossy()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0)
    else {
        return Ok(None);
    };
    let Some(owner) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return Ok(None);
    };
    match test_kill_process(owner) {
        Ok(()) => Ok(Some(pid)),
        Err(rustix::io::Errno::SRCH) => Ok(None),
        Err(error) => Err(Error::Read(path.into(), error.into())),
    }
}

fn executable(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    env::split_paths(&env::var_os("PATH")?)
        .map(|p| p.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}

fn python_available() -> Result<bool, Error> {
    let fallbacks = env::var("ORCH_PYTHON_FALLBACKS")
        .unwrap_or_else(|_| "/opt/homebrew/bin/python3 /usr/local/bin/python3".into());
    let python = variable("ORCH_PYTHON3");
    let candidates = python
        .iter()
        .map(String::as_str)
        .chain(["python3"])
        .chain(fallbacks.split_whitespace())
        .chain(["python3.14", "python3.13", "python3.12", "python3.11"]);
    let args = [
        "-I",
        "-B",
        "-S",
        "-c",
        "import sys;sys.exit(sys.version_info < (3,11))",
    ];
    for candidate in candidates {
        if executable(candidate).is_some() && succeeds(candidate, &args)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn preflight() -> Result<(), Error> {
    if executable("jq").is_none() {
        return Err(Error::Refused("jq not found".into()));
    }
    if !python_available()? {
        return Err(Error::Refused("Python 3.11 or newer not found".into()));
    }
    Ok(())
}

use super::{Paths, run};
use crate::external::{remote::background::Pause, setup::child::capture_command};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use subprocess::{Exec, Redirection};

const USAGE_ERROR: i32 = 2;

fn state() -> io::Result<PathBuf> {
    Ok(Paths::from_env()
        .map_err(io::Error::other)?
        .orch
        .state("remote"))
}

pub(super) fn replace(
    launcher: &Path,
    install: impl FnOnce() -> io::Result<PathBuf>,
    progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    let pause = Pause::update(state()?)?;
    let Some(pause) = pause else { return install() };
    let binary = match install() {
        Ok(binary) => binary,
        Err(error) => return Err(pause.rollback(launcher, error)),
    };
    let probe = Exec::cmd(&binary)
        .args(["remote", "--help"])
        .stdin(Redirection::Null);
    let unsupported = capture_command(probe, Duration::from_secs(5))
        .is_ok_and(|result| result.status.code() == Some(USAGE_ERROR));
    if unsupported {
        pause.finish()?;
        progress("The remote app is not part of this release and is now off.");
    } else {
        pause.enable()?;
    }
    Ok(binary)
}

pub(super) fn restart(binary: &Path) -> io::Result<()> {
    if state()?.join("background.json").try_exists()? {
        let command = Exec::cmd(binary).args(["remote", "restart-background"]);
        run(command, 90, "Restarting the remote app")?;
    }
    Ok(())
}

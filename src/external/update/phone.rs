use super::{Paths, run};
use crate::external::{remote::background::Pause, setup::child::capture_command};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};
use subprocess::{Exec, Redirection};

fn state() -> io::Result<PathBuf> {
    Ok(Paths::from_env()
        .map_err(io::Error::other)?
        .orch
        .state("remote"))
}

pub(super) fn replace(
    install: impl FnOnce() -> io::Result<PathBuf>,
    progress: &impl Fn(&str),
) -> io::Result<PathBuf> {
    let pause = Pause::begin(state()?).map_err(|error| {
        io::Error::other(format!(
            "Cannot stop the phone app: {error}. Check orch remote status and retry the update."
        ))
    })?;
    let Some(pause) = pause else { return install() };
    let binary = match install() {
        Ok(binary) => binary,
        Err(error) => return Err(pause.rollback(error)),
    };
    let probe = Exec::cmd(&binary)
        .args(["remote", "--help"])
        .stdin(Redirection::Null);
    let result = capture_command(probe, Duration::from_secs(5))?;
    if result.status.success() {
        pause.enable()?;
    } else {
        pause.finish()?;
        progress("The phone app is not part of this release and is now off.");
    }
    Ok(binary)
}

pub(super) fn restart(binary: &Path) -> io::Result<()> {
    if state()?.join("background.json").try_exists()? {
        let command = Exec::cmd(binary).args(["remote", "restart-background"]);
        run(command, 90, "Restarting the phone app")?;
    }
    Ok(())
}

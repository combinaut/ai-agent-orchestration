use super::{Path, Result, fs};
use rustix::event::{PollFd, PollFlags, poll};
use std::os::unix::net::UnixListener;

pub(super) fn competitor(home: &Path, case: &str) -> Result<Option<UnixListener>> {
    if case == "race" {
        return Ok(Some(UnixListener::bind(home.join("herdr.sock"))?));
    }
    Ok(None)
}

pub(super) fn serve(home: &Path, case: &str) -> Result {
    let listener = if case == "race" {
        UnixListener::bind(home.join("loser.sock"))?
    } else {
        UnixListener::bind(home.join("herdr.sock"))?
    };
    fs::write(home.join("ready"), "")?;
    let mut fds = [PollFd::new(&listener, PollFlags::IN)];
    let timeout = std::time::Duration::from_secs(10).try_into()?;
    if poll(&mut fds, Some(&timeout))? == 1 {
        listener.accept()?;
    }
    Ok(())
}

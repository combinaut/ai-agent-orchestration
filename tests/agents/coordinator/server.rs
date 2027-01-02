use super::{Path, Result, fs};
use rustix::event::{PollFd, PollFlags, poll};
use std::os::unix::net::UnixListener;

pub(super) fn attach(home: &Path, case: &str) -> Result {
    if case == "race" {
        std::os::unix::net::UnixStream::connect(home.join("loser.sock"))?;
    }
    fs::write(home.join("attached"), "")?;
    Ok(())
}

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
    if case == "resume" {
        return serve_resume(home, &listener);
    }
    fs::write(home.join("ready"), "")?;
    let mut fds = [PollFd::new(&listener, PollFlags::IN)];
    let timeout = std::time::Duration::from_secs(10).try_into()?;
    if poll(&mut fds, Some(&timeout))? == 1 {
        listener.accept()?;
    }
    Ok(())
}

fn serve_resume(home: &Path, listener: &UnixListener) -> Result {
    let done = UnixListener::bind(home.join("start-done"))?;
    fs::write(home.join("ready"), "")?;
    let timeout = std::time::Duration::from_secs(10).try_into()?;
    let mut peer = [PollFd::new(listener, PollFlags::IN)];
    assert_eq!(poll(&mut peer, Some(&timeout))?, 1);
    let _connection = listener.accept()?;
    let mut release = [PollFd::new(&done, PollFlags::IN)];
    assert_eq!(poll(&mut release, Some(&timeout))?, 1);
    Ok(())
}

use super::download::Download;
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGKILL, SIGTERM},
    iterator::Signals,
};
use std::{io, time::Duration};
use subprocess::{Exec, ExecExt, Job, Redirection, unix::JobExt};

const POLL: Duration = Duration::from_millis(100);
const MAX_ERROR: usize = 16 * 1024;

pub(super) fn run(cmd: Exec, mut download: Download<'_>) -> io::Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM])?;
    let mut job = cmd
        .setpgid()
        .stdin(Redirection::Null)
        .stdout(Redirection::Null)
        .stderr(Redirection::Pipe)
        .start()?;
    let result = collect(&mut job, &mut signals, &mut download);
    if result.is_err() && job.poll().is_none() {
        let _ = job.send_signal_group(SIGKILL);
        job.wait()?;
    }
    result
}

fn collect(job: &mut Job, signals: &mut Signals, download: &mut Download<'_>) -> io::Result<()> {
    let mut reader = job.communicate()?.limit_time(POLL).limit_size(MAX_ERROR);
    let mut stderr = Vec::new();
    loop {
        cancelled(signals)?;
        download.tick();
        let result = reader.read_to(io::sink(), &mut stderr);
        if stderr.len() >= MAX_ERROR {
            return Err(io::Error::other("Release download error output too large"));
        }
        match result {
            Ok(()) => break,
            Err(e) if e.kind() == io::ErrorKind::TimedOut => (),
            Err(e) => return Err(e),
        }
    }
    loop {
        cancelled(signals)?;
        download.tick();
        if let Some(status) = job.wait_timeout(POLL)? {
            return finish(status, &stderr);
        }
    }
}

fn cancelled(signals: &mut Signals) -> io::Result<()> {
    if signals.pending().next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Download cancelled.",
        ));
    }
    Ok(())
}

fn finish(status: subprocess::ExitStatus, stderr: &[u8]) -> io::Result<()> {
    if status.success() {
        return Ok(());
    }
    if status.code() == Some(28) {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The download stalled or could not connect. Check your connection and run it again.",
        ));
    }
    let detail = String::from_utf8_lossy(stderr);
    Err(io::Error::other(format!(
        "Release download failed ({status}): {}",
        detail.trim()
    )))
}

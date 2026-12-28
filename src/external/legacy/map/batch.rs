use super::{Blob, Duration, Error, Instant, Result, Rows, Rules, git};
use rustix::{
    event::{PollFd, PollFlags, poll},
    process::{Pid, Signal, kill_process_group},
};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, Write},
};
use subprocess::{ExecExt, Redirection};

struct Pipe(File, Instant);
impl Read for Pipe {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let timeout = self
            .1
            .checked_duration_since(Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?
            .try_into()
            .map_err(io::Error::other)?;
        if poll(&mut [PollFd::new(&self.0, PollFlags::IN)], Some(&timeout))? == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.0.read(buf)
    }
}

pub(super) fn read<'a>(
    repo: &str,
    batch: &[Blob<'a>],
    rules: &'a Rules,
    rows: &mut Rows<'a>,
    end: Instant,
) -> Result<()> {
    let deadline = end.min(Instant::now() + Duration::from_secs(60));
    let mut ids = tempfile::tempfile()?;
    for blob in batch {
        writeln!(ids, "{}", blob.id)?;
    }
    ids.rewind()?;
    let mut job = git(repo)
        .args(["cat-file", "--batch"])
        .setpgid()
        .stdin(ids)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Null)
        .start()?;
    let output = job
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no cat-file pipe"))?;
    let mut data = BufReader::with_capacity(1024 * 1024, Pipe(output, deadline));
    let result = batch
        .iter()
        .try_for_each(|blob| blob.collect(&mut data, rules, rows, deadline));
    drop(data);
    finish(&job, deadline, result)
}
fn finish(job: &subprocess::Job, deadline: Instant, result: Result<()>) -> Result<()> {
    let left = deadline.saturating_duration_since(Instant::now());
    if result.is_ok()
        && let Some(status) = job.wait_timeout(left)?
    {
        return if status.success() {
            Ok(())
        } else {
            Err(Error::Invalid(format!("git cat-file failed: {status:?}")))
        };
    }
    if let Some(pid) = i32::try_from(job.pid()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
    job.wait()?;
    result?;
    Err(io::Error::from(io::ErrorKind::TimedOut).into())
}

impl<'a> Blob<'a> {
    fn collect(
        &self,
        data: &mut BufReader<Pipe>,
        rules: &'a Rules,
        rows: &mut Rows<'a>,
        deadline: Instant,
    ) -> Result<()> {
        if Instant::now() >= deadline {
            return Err(io::Error::from(io::ErrorKind::TimedOut).into());
        }
        let header = format!("{} blob {}\n", self.id, self.size);
        expect(data, header.as_bytes())?;
        let mut body = data.take(self.size as u64);
        let kinds = rules.select(self.path).kinds(&mut body)?;
        if body.limit() != 0 {
            return Err(Error::Invalid(format!("short read for {}", self.path)));
        }
        expect(data, b"\n")?;
        rows.extend(kinds.into_iter().map(|kind| (kind, self.path)));
        Ok(())
    }
}
fn expect(data: &mut impl Read, expected: &[u8]) -> Result<()> {
    let mut bytes = vec![0; expected.len()];
    data.read_exact(&mut bytes)?;
    if bytes != expected {
        return Err(Error::Invalid("invalid git cat-file response".into()));
    }
    Ok(())
}

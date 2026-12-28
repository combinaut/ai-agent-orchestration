use crate::domain::open_work::{Failure, Git};
use std::{
    env, io,
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, Redirection, unix::JobExt};

pub(crate) struct Local(pub Instant);
const CAP: usize = 1024 * 1024;
impl Git for Local {
    fn query(&self, path: &str, args: &[&str]) -> Result<String, Failure> {
        let (code, output, errors) = self.call(path, args).map_err(|e| Failure {
            code: None,
            detail: e.to_string(),
        })?;
        if code != Some(0) {
            return Err(Failure {
                code,
                detail: String::from_utf8_lossy(&errors).into_owned(),
            });
        }
        if output.iter().all(u8::is_ascii_whitespace) {
            return Err(Failure {
                code,
                detail: "git empty response".into(),
            });
        }
        String::from_utf8(output)
            .map(|s| s.trim().to_owned())
            .map_err(|e| Failure {
                code,
                detail: e.to_string(),
            })
    }
}
impl Local {
    fn call(&self, path: &str, args: &[&str]) -> io::Result<(Option<u32>, Vec<u8>, Vec<u8>)> {
        let end = self.0.min(Instant::now() + Duration::from_secs(5));
        let left = || end.saturating_duration_since(Instant::now());
        if left().is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut job = Exec::cmd("git")
            .env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("HOME", env::var_os("HOME").unwrap_or_default())
            .env("LC_ALL", "C")
            .arg("-C")
            .arg(path)
            .args(args.iter().copied())
            .stdout(Redirection::Pipe)
            .stderr(Redirection::Pipe)
            .setpgid()
            .start()?;
        let result = capture(&mut job, &left);
        if result.is_err() {
            let _ = job.send_signal_group(signal_hook::consts::SIGKILL);
        }
        result
    }
}
fn capture(
    job: &mut subprocess::Job,
    left: &impl Fn() -> Duration,
) -> io::Result<(Option<u32>, Vec<u8>, Vec<u8>)> {
    let (out, err) = job
        .communicate()?
        .limit_size(CAP)
        .limit_time(left())
        .read()?;
    if out.len() + err.len() >= CAP {
        return Err(io::Error::other("oversized git response"));
    }
    let status = job.wait_timeout(left())?.ok_or(io::ErrorKind::TimedOut)?;
    Ok((status.code(), out, err))
}

use super::{Result, error};
use std::time::{Duration, Instant};
use subprocess::{Exec, ExecExt, Redirection, unix::JobExt};
pub(super) struct Output {
    pub code: u32,
    pub text: String,
}
impl Output {
    pub(super) fn success(self) -> Result<String> {
        if self.code == 0 {
            Ok(self.text)
        } else {
            Err(error(format!("exit {}: {}", self.code, self.text.trim())))
        }
    }
}
pub(super) fn capture(cmd: Exec, seconds: u64) -> Result<Output> {
    let timeout = Duration::from_secs(seconds);
    let end = Instant::now() + timeout;
    let mut job = cmd
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Merge)
        .setpgid()
        .start()?;
    let cap = 8 * 1024 * 1024;
    let output = job
        .communicate()?
        .limit_size(cap)
        .limit_time(timeout)
        .read();
    if output.is_err() || output.as_ref().is_ok_and(|(v, _)| v.len() >= cap) {
        stop(&mut job);
        return Err(error("dispatch command timed out or exceeded output limit"));
    }
    let Some(status) = job.wait_timeout(end.saturating_duration_since(Instant::now()))? else {
        stop(&mut job);
        return Err(error("dispatch command timed out"));
    };
    Ok(Output {
        code: status.code().unwrap_or(1),
        text: String::from_utf8_lossy(&output?.0).into_owned(),
    })
}
fn stop(child: &mut subprocess::Job) {
    let _ = child.send_signal_group(signal_hook::consts::SIGTERM);
    if child
        .wait_timeout(Duration::from_secs(2))
        .ok()
        .flatten()
        .is_none()
    {
        let _ = child.send_signal_group(signal_hook::consts::SIGKILL);
        let _ = child.wait_timeout(Duration::from_secs(1));
    }
    child.detach();
}

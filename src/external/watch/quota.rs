use super::{Duration, Read, Value, Write};
use crate::external::quota_probe::{self, GEMINI_ARGS, Gemini};
use std::{
    env,
    io::{BufRead, BufReader},
    os::{fd::OwnedFd, unix::net::UnixStream},
    process::{Command, Stdio},
    time::Instant,
};
use subprocess::{Exec, Redirection};

pub(crate) fn codex() -> Option<Value> {
    let (stream, peer) = UnixStream::pair().ok()?;
    let fd = OwnedFd::from(peer);
    let mut child = Command::new("codex")
        .args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::from(fd))
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let result = child
        .stdin
        .take()
        .and_then(|mut stdin| rpc(&mut stdin, &stream));
    let _ = child.kill();
    let _ = child.wait();
    result
}
fn rpc(stdin: &mut impl Write, stream: &UnixStream) -> Option<Value> {
    let deadline = Instant::now() + Duration::from_secs(6);
    writeln!(stdin, "{}", quota_probe::initialize()).ok()?;
    let mut lines = BufReader::new(stream.take(1024 * 1024)).lines();
    for _ in 0..64 {
        stream
            .set_read_timeout(Some(deadline.checked_duration_since(Instant::now())?))
            .ok()?;
        let mut reply: Value = serde_json::from_str(&lines.next()?.ok()?).ok()?;
        if reply["id"] == 2 {
            return reply["result"].is_object().then(|| reply["result"].take());
        }
        if reply["id"] != 1 || !reply["result"].is_object() {
            continue;
        }
        writeln!(stdin, "{}", quota_probe::initialized()).ok()?;
        writeln!(stdin, "{}", quota_probe::limits()).ok()?;
    }
    None
}
pub(crate) fn gemini() -> Option<Value> {
    let gemini = Gemini::new(".tmp", "/usr/bin/false", &env::var_os("PATH")?)?;
    let mut command = Exec::cmd("agy").args(GEMINI_ARGS).cwd(gemini.dir.path());
    for (key, value) in gemini.env() {
        command = command.env(key, value);
    }
    let mut job = command
        .stdin(Redirection::Null)
        .stderr(Redirection::Null)
        .stdout(Redirection::Pipe)
        .start()
        .ok()?;
    let output = job
        .communicate()
        .ok()?
        .limit_size(1024 * 1024)
        .limit_time(Duration::from_secs(6))
        .read();
    let _ = job.kill();
    let data: Value = serde_json::from_slice(&output.ok()?.0).ok()?;
    if data["status"] != "SUCCESS" || data["command"]["name"] != "usage" {
        return None;
    }
    Some(data["command"]["data"]["groups"].clone())
}

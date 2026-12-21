use super::{Duration, Read, Value, Write, json};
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
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"orch-usage","version":"1"}}});
    writeln!(stdin, "{init}").ok()?;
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
        writeln!(stdin, "{}", json!({"jsonrpc":"2.0","method":"initialized"})).ok()?;
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc":"2.0","id":2,"method":"account/rateLimits/read"})
        )
        .ok()?;
    }
    None
}
pub(crate) fn gemini() -> Option<Value> {
    let dir = tempfile::tempdir().ok()?;
    for name in ["open", "xdg-open"] {
        std::os::unix::fs::symlink("/usr/bin/false", dir.path().join(name)).ok()?;
    }
    let path = env::var_os("PATH")?;
    let path =
        env::join_paths(std::iter::once(dir.path().to_path_buf()).chain(env::split_paths(&path)))
            .ok()?;
    let mut job = Exec::cmd("agy")
        .args(["-p", "/usage", "--output-format", "json"])
        .cwd(dir.path())
        .env("PATH", path)
        .env("BROWSER", dir.path().join("open"))
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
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

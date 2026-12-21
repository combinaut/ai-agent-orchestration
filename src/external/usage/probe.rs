use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    process::{Pid, Signal, kill_process_group},
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::unix::fs::symlink,
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

const MAX: usize = 1 << 20;
const TICK: Duration = Duration::from_millis(100);

struct Probe<'a> {
    child: Child,
    deadline: Instant,
    stop: &'a dyn Fn() -> bool,
    data: Vec<u8>,
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        let _ = self.child.wait();
    }
}

impl<'a> Probe<'a> {
    fn start(cmd: &mut Command, stop: &'a dyn Fn() -> bool) -> Option<Self> {
        if stop() {
            return None;
        }
        let deadline = Instant::now() + Duration::from_secs(6);
        let child = cmd
            .process_group(0)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        Some(Self {
            child,
            deadline,
            stop,
            data: Vec::new(),
        })
    }

    fn tick(&self) -> Option<Duration> {
        if (self.stop)() {
            return None;
        }
        self.deadline
            .checked_duration_since(Instant::now())
            .map(|t| t.min(TICK))
    }

    fn chunk(&mut self) -> Option<bool> {
        let tick = self.tick()?;
        let out = self.child.stdout.as_mut()?;
        let mut fds = [PollFd::new(out, PollFlags::IN)];
        if poll(&mut fds, Some(&Timespec::try_from(tick).ok()?)).ok()? == 0 {
            return Some(true);
        }
        let mut buf = [0; 8192];
        let size = out.read(&mut buf).ok()?;
        if self.data.len() + size > MAX {
            return None;
        }
        self.data.extend_from_slice(&buf[..size]);
        Some(size > 0)
    }

    fn send(&mut self, mut message: Value) -> Option<()> {
        message["jsonrpc"] = "2.0".into();
        writeln!(self.child.stdin.as_mut()?, "{message}").ok()
    }

    fn reply(&mut self, start: &mut usize) -> Option<Value> {
        let mut offset = *start;
        loop {
            if let Some(n) = self.data[offset..].iter().position(|b| *b == b'\n') {
                let end = offset + n;
                let message = serde_json::from_slice(&self.data[*start..end]).ok()?;
                *start = end + 1;
                return Some(message);
            }
            offset = self.data.len();
            if !self.chunk()? {
                return None;
            }
        }
    }

    fn rpc(mut self) -> Option<Value> {
        self.send(json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"orch-usage","version":"1"}}}))?;
        let mut start = 0;
        let mut requested = false;
        while let Some(reply) = self.reply(&mut start) {
            match reply["id"].as_u64() {
                Some(1) if !requested => {
                    reply.get("result")?;
                    self.send(json!({"method":"initialized"}))?;
                    self.send(json!({"id":2,"method":"account/rateLimits/read"}))?;
                    requested = true;
                }
                Some(2) if requested => {
                    return reply.get("result").filter(|v| v.is_object()).cloned();
                }
                _ => {}
            }
        }
        None
    }

    fn report(mut self) -> Option<Value> {
        while self.chunk()? {}
        while let Some(tick) = self.tick() {
            if let Some(status) = self.child.try_wait().ok()? {
                return status
                    .success()
                    .then(|| serde_json::from_slice(&self.data).ok())
                    .flatten();
            }
            std::thread::sleep(tick);
        }
        None
    }
}

pub(super) fn codex(stop: &dyn Fn() -> bool) -> Option<Value> {
    let mut cmd = Command::new("codex");
    cmd.args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped());
    Probe::start(&mut cmd, stop)?.rpc()
}

pub(super) fn gemini(stop: &dyn Fn() -> bool) -> Option<Value> {
    let dir = tempfile::Builder::new()
        .prefix("orch-agy-usage-")
        .tempdir()
        .ok()?;
    let target = if Path::new("/usr/bin/false").exists() {
        "/usr/bin/false"
    } else {
        "/bin/false"
    };
    for file in ["open", "xdg-open"] {
        symlink(target, dir.path().join(file)).ok()?;
    }
    let mut cmd = Command::new("agy");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let paths = std::iter::once(dir.path().to_path_buf()).chain(std::env::split_paths(&path));
    cmd.args(["-p", "/usage", "--output-format", "json"])
        .stdin(Stdio::null())
        .current_dir(dir.path())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .env("BROWSER", dir.path().join("open"))
        .env("PATH", std::env::join_paths(paths).ok()?);
    Probe::start(&mut cmd, stop)?.report()
}

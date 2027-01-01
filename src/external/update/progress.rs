use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, Redirection};

struct Steps<F> {
    publish: F,
    line: Vec<u8>,
    last: String,
    count: usize,
    deadline: Instant,
}

impl<F: Fn(&str)> Write for Steps<F> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(timeout());
        }
        self.count += bytes.len();
        if self.count > 16 * 1024 * 1024 {
            return Err(io::Error::other("Setup output exceeds 16 MiB"));
        }
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                self.complete();
            }
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
impl<F: Fn(&str)> Steps<F> {
    fn complete(&mut self) {
        let line = String::from_utf8_lossy(&self.line);
        let text = line.trim();
        if text.starts_with("@step ") && text.len() <= 256 {
            (self.publish)(text);
        } else if !text.is_empty() {
            self.last = text.chars().take(512).collect();
        }
        self.line.clear();
    }
}

fn timeout() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "Setup timed out")
}

pub(super) fn refresh(binary: &Path, publish: impl Fn(&str)) -> io::Result<()> {
    let limit = Duration::from_secs(300);
    let mut steps = Steps {
        publish,
        deadline: Instant::now() + limit,
        count: 0,
        last: String::new(),
        line: Vec::new(),
    };
    let mut signals = signal_hook::iterator::Signals::new([
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGTERM,
    ])?;
    let mut job = setup(binary)?;
    let pid = i32::try_from(job.pid())
        .ok()
        .and_then(Pid::from_raw)
        .ok_or_else(|| io::Error::other("missing setup pid"))?;
    let handle = signals.handle();
    let listener = std::thread::Builder::new()
        .name("refresh-signals".into())
        .spawn(move || {
            if signals.forever().next().is_some() {
                let _ = kill_process_group(pid, Signal::INT);
            }
        })?;
    (steps.publish)("Refreshing skills and hooks...");
    let result = capture(&mut job, &mut steps, limit);
    handle.close();
    listener
        .join()
        .map_err(|_| io::Error::other("setup signal listener failed"))?;
    result
}

fn capture(
    job: &mut subprocess::Job,
    steps: &mut Steps<impl Fn(&str)>,
    limit: Duration,
) -> io::Result<()> {
    let result = job
        .communicate()?
        .limit_time(limit)
        .read_to(&mut *steps, &mut io::sink());
    if result.is_ok()
        && let Some(status) =
            job.wait_timeout(steps.deadline.saturating_duration_since(Instant::now()))?
    {
        steps.complete();
        return if status.success() {
            Ok(())
        } else if steps.last.trim().is_empty() {
            Err(io::Error::other("orch setup was stopped"))
        } else {
            Err(io::Error::other(format!(
                "orch setup failed: {}",
                steps.last
            )))
        };
    }
    if let Some(pid) = i32::try_from(job.pid()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
    let _ = job.wait();
    result?;
    Err(timeout())
}

pub(super) fn display(text: &str) -> String {
    let mut steps: Vec<(&str, &str)> = Vec::new();
    let mut lines = Vec::new();
    let mut download = None;
    for line in text.lines() {
        if line.starts_with("Downloading orch  ") {
            record_download(&mut lines, &mut download, line);
            continue;
        }
        let Some((status, name)) = line.strip_prefix("@step ").and_then(|s| s.split_once(' '))
        else {
            lines.push(line.to_owned());
            continue;
        };
        if let Some(step) = steps.iter_mut().find(|(label, _)| *label == name) {
            step.1 = status;
        } else if steps.len() < 16 {
            steps.push((name, status));
        }
    }
    let at = lines.len().min(2);
    lines.splice(
        at..at,
        steps.into_iter().map(|(name, status)| {
            format!(
                "{:8} {name}",
                if status == "plan" { "waiting" } else { status }
            )
        }),
    );
    lines.join("\n")
}

fn record_download(lines: &mut Vec<String>, position: &mut Option<usize>, line: &str) {
    if let Some(index) = *position {
        line.clone_into(&mut lines[index]);
        return;
    }
    *position = Some(lines.len());
    lines.push(line.to_owned());
}

fn setup(binary: &Path) -> io::Result<subprocess::Job> {
    Exec::cmd(binary)
        .arg("setup")
        .env("ORCH_INSTALL_PROGRESS", "1")
        .setpgid()
        .stdin(Redirection::Null)
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Merge)
        .start()
}

#[test]
fn popup_shows_latest_download_once() {
    let log = "Getting release...\nDownloading orch  12%\nDownloading orch  42%\nRefreshing...\n";
    assert_eq!(
        display(log),
        "Getting release...\nDownloading orch  42%\nRefreshing..."
    );
}
#[cfg(feature = "remote")]
pub(super) fn restart_remote(binary: &Path) -> io::Result<()> {
    let state = super::Paths::from_env()
        .map_err(io::Error::other)?
        .orch
        .state("remote");
    if state.join("background.json").try_exists()? {
        let command = Exec::cmd(binary).args(["remote", "restart-background"]);
        super::run(
            command,
            90,
            "Restarting the phone app (requires a remote build)",
        )?;
    }
    Ok(())
}

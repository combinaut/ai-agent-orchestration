mod settings;
use crate::domain::guard::{Content, Facts};
use std::io;
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use subprocess::{Capture, Exec, Job, Redirection};

pub(crate) struct System {
    start: Instant,
    error: std::cell::Cell<Option<&'static str>>,
}
impl System {
    fn unreadable(&self) -> Content {
        self.error.set(Some("Cannot read the guard input file."));
        Content::Special
    }
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            error: std::cell::Cell::new(None),
        }
    }
}
impl Facts for System {
    fn input_error(&self) -> Option<&'static str> {
        self.error.get()
    }
    fn home(&self) -> PathBuf {
        env::home_dir().unwrap_or_else(|| {
            self.error.set(Some("Cannot resolve the home directory."));
            PathBuf::new()
        })
    }
    fn variable(&self, key: &str) -> Option<String> {
        match env::var(key) {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            Err(env::VarError::NotUnicode(_)) => {
                self.error.set(Some("Cannot decode a shell variable."));
                None
            }
        }
    }
    fn directory(&self, path: &Path) -> Option<PathBuf> {
        path.is_dir().then(|| path.canonicalize().ok()).flatten()
    }
    fn expired(&self) -> bool {
        self.start.elapsed() >= Duration::from_secs(5)
    }
    fn file(&self, path: &Path, limit: u64) -> Content {
        let meta = match path.metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Content::Missing,
            Err(_) => return self.unreadable(),
        };
        if !meta.is_file() {
            return Content::Special;
        }
        let mut bytes = vec![];
        if fs::File::open(path)
            .and_then(|file| file.take(limit).read_to_end(&mut bytes))
            .is_err()
        {
            return self.unreadable();
        }
        if bytes.contains(&0) && !bytes.starts_with(b"#!") {
            return Content::Special;
        }
        match String::from_utf8(bytes) {
            Ok(text) => Content::Text(text),
            Err(error) if meta.len() > limit && error.utf8_error().error_len().is_none() => {
                let end = error.utf8_error().valid_up_to();
                let mut bytes = error.into_bytes();
                bytes.truncate(end);
                String::from_utf8(bytes).map_or_else(|_| self.unreadable(), Content::Text)
            }
            Err(_) => self.unreadable(),
        }
    }
    fn git(&self, cwd: &Path, opts: &[&str], args: &[&str]) -> String {
        read_git(cwd, opts, args).unwrap_or_else(|_| {
            self.error
                .set(Some("Cannot read Git repository information."));
            String::new()
        })
    }
    fn big(&self, root: &Path) -> Result<bool, String> {
        let root = root.canonicalize().unwrap_or_else(|_| root.into());

        let common = self.git(
            &root,
            &[],
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        );
        let main = Path::new(&common)
            .parent()
            .filter(|_| common.ends_with("/.git"))
            .unwrap_or(&root);
        settings::big(main, &root)
    }
}
fn read_git(cwd: &Path, opts: &[&str], args: &[&str]) -> io::Result<String> {
    let job = Exec::cmd("git")
        .arg("-C")
        .arg(cwd)
        .args(opts.iter().copied())
        .args(args.iter().copied())
        .stdin(Redirection::Null)
        .stderr(Redirection::Null);
    let result = capture(job, Duration::from_secs(1))?;
    if !result.success() {
        return Ok(String::new());
    }
    let text = std::str::from_utf8(&result.stdout).map_err(io::Error::other)?;
    Ok(text.trim().to_owned())
}
pub(crate) fn strict(payload: &serde_json::Value) -> io::Result<Capture> {
    let job = Exec::cmd(env::current_exe()?)
        .args(["guard", "--strict-errors"])
        .stdin(serde_json::to_vec(payload)?)
        .stderr(Redirection::Pipe);
    capture(job, Duration::from_secs(8))
}
fn capture(command: Exec, timeout: Duration) -> io::Result<Capture> {
    let mut job = command.stdout(Redirection::Pipe).start()?;
    let result = read_output(&mut job, timeout);
    if result.is_err() {
        let _ = job.kill();
        let _ = job.wait();
    }
    result
}
fn read_output(job: &mut Job, timeout: Duration) -> io::Result<Capture> {
    let start = Instant::now();
    let (stdout, stderr) = job
        .communicate()?
        .limit_time(timeout)
        .limit_size(65537)
        .read()?;
    if stdout.len() + stderr.len() > 65536 {
        return Err(io::Error::other("guard child output exceeded 64 KiB"));
    }
    let exit_status = job
        .wait_timeout(timeout.saturating_sub(start.elapsed()))?
        .ok_or(io::ErrorKind::TimedOut)?;
    Ok(Capture {
        stdout,
        stderr,
        exit_status,
    })
}

#[cfg(test)]
mod tests;

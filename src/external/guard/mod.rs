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

pub(crate) struct System(pub(crate) Instant);
impl Facts for System {
    fn home(&self) -> PathBuf {
        env::home_dir().unwrap_or_default()
    }
    fn variable(&self, key: &str) -> Option<String> {
        env::var(key).ok()
    }
    fn directory(&self, path: &Path) -> Option<PathBuf> {
        path.is_dir().then(|| path.canonicalize().ok()).flatten()
    }
    fn expired(&self) -> bool {
        self.0.elapsed() >= Duration::from_secs(5)
    }
    fn file(&self, path: &Path, limit: u64) -> Content {
        let Ok(meta) = path.metadata() else {
            return Content::Missing;
        };
        if !meta.is_file() {
            return Content::Special;
        }
        let mut bytes = vec![];
        if fs::File::open(path)
            .and_then(|file| file.take(limit).read_to_end(&mut bytes))
            .is_err()
        {
            return Content::Missing;
        }
        Content::Text(String::from_utf8_lossy(&bytes).into_owned())
    }
    fn git(&self, cwd: &Path, opts: &[&str], args: &[&str]) -> String {
        read_git(cwd, opts, args).unwrap_or_default()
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
fn read_git(cwd: &Path, opts: &[&str], args: &[&str]) -> Option<String> {
    let job = Exec::cmd("git")
        .arg("-C")
        .arg(cwd)
        .args(opts.iter().copied())
        .args(args.iter().copied())
        .stdin(Redirection::Null)
        .stderr(Redirection::Null);
    let result = capture(job, Duration::from_secs(1)).ok()?;
    result
        .success()
        .then(|| result.stdout_str().trim().to_owned())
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

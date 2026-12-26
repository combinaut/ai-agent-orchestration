use super::{Duration, Path, PathBuf, fs, io, lock_file, orch_executable, save};
use crate::{
    domain::questions::{text::Question, valid},
    external::setup::child::capture_command,
};
use sha2::{Digest, Sha256};
use std::process::{Child, Command, Stdio};
use subprocess::Exec;

pub(crate) struct Document {
    path: PathBuf,
    digest: String,
    pub(crate) question: Question,
}
impl Document {
    pub(crate) fn lease(&self) -> io::Result<fs::File> {
        Self::acquire(&self.path)
    }
    pub(super) fn acquire(path: &Path) -> io::Result<fs::File> {
        crate::external::popup::try_lock(&path.with_extension("live"))
    }
    pub(crate) fn read(path: &Path) -> io::Result<Self> {
        if path.extension().is_none_or(|e| e != "md")
            || !path.file_stem().and_then(|s| s.to_str()).is_some_and(valid)
            || !path.is_file()
        {
            return Err(io::Error::other(format!(
                "question is not a regular file: {}",
                path.display()
            )));
        }
        let raw = fs::read_to_string(path)?;
        Ok(Self {
            path: std::path::absolute(path)?,
            digest: hex::encode(Sha256::digest(&raw)),
            question: Question::parse(&raw),
        })
    }
    pub(crate) fn refresh(&mut self) -> io::Result<bool> {
        let raw = fs::read_to_string(&self.path)?;
        let digest = hex::encode(Sha256::digest(&raw));
        if digest == self.digest {
            return Ok(false);
        }
        self.digest = digest;
        self.question = Question::parse(&raw);
        Ok(true)
    }
    pub(super) fn check(path: &Path, digest: &str) -> io::Result<()> {
        if hex::encode(Sha256::digest(fs::read(path)?)) != digest {
            return Err(io::Error::other(
                "The question changed. Check the choices before answering.",
            ));
        }
        Ok(())
    }
    pub(crate) fn answer(&self, text: &str, cancelled: impl Fn() -> bool) -> io::Result<()> {
        let guard = lock_file(self.path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        if let Some(file) = &guard {
            crate::external::agents::lock::until(
                file,
                std::time::Instant::now() + Duration::from_secs(60),
                Duration::from_millis(50),
                cancelled,
            )?;
        }
        Self::check(&self.path, &self.digest)?;
        if text.len() >= 4096 {
            return Err(io::Error::other("Answer exceeds 4095 bytes."));
        }
        save(&self.path.with_extension("answer"), text)
    }
    pub(crate) fn launch(&self, until: Option<&jiff::ZonedDateTime>) -> io::Result<Child> {
        let mut cmd = Command::new(orch_executable()?);
        cmd.arg("question-finish").arg(&self.path).arg(&self.digest);
        if let Some(when) = until {
            cmd.arg(when.timestamp().to_string());
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }
    pub(crate) fn render(&self, width: u16) -> Option<Vec<u8>> {
        let bin = which::which("mdcat").unwrap_or_else(|_| "/opt/homebrew/bin/mdcat".into());
        let cmd = Exec::cmd(bin)
            .args([
                "--ansi",
                "--local",
                "--no-pager",
                "--columns",
                &width.to_string(),
            ])
            .stdin(self.question.markdown.clone());
        let out = capture_command(cmd, Duration::from_secs(5)).ok()?;
        out.status.success().then_some(out.stdout)
    }
}

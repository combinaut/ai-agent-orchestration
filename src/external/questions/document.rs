use super::{Duration, Path, PathBuf, fs, io, lock, save};
use crate::{
    domain::questions::{text::Question, valid},
    external::setup::child::capture_command,
};
use sha2::{Digest, Sha256};
use std::{
    env,
    process::{Child, Command, Stdio},
};
use subprocess::Exec;

pub(crate) struct Document {
    path: PathBuf,
    digest: String,
    pub(crate) question: Question,
}
impl Document {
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
    pub(super) fn check(path: &Path, digest: &str) -> io::Result<()> {
        if hex::encode(Sha256::digest(fs::read(path)?)) != digest {
            return Err(io::Error::other(
                "The question changed. Reopen it before answering.",
            ));
        }
        Ok(())
    }
    pub(crate) fn answer(&self, text: &str) -> io::Result<()> {
        let _guard = lock(self.path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        Self::check(&self.path, &self.digest)?;
        if text.len() >= 4096 {
            return Err(io::Error::other("Answer exceeds 4095 bytes."));
        }
        save(&self.path.with_extension("answer"), text)
    }
    pub(crate) fn launch(&self, until: Option<&jiff::ZonedDateTime>) -> io::Result<Child> {
        let mut cmd = Command::new(env::current_exe()?);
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

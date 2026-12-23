use std::io::{Read, Seek};
use std::time::Duration;
use subprocess::{Exec, ExitStatus, Job, Redirection};

use crate::domain::reviews::{Error, History, Result, Sha};

pub(crate) struct Git;

#[cfg(test)]
mod tests;

pub(crate) fn run(args: &[&str]) -> Result<(bool, String)> {
    capture(
        command()?.args(args.iter().copied()),
        Duration::from_secs(30),
    )
}

fn capture(command: Exec, timeout: Duration) -> Result<(bool, String)> {
    let mut output = tempfile::tempfile()?;
    let job = command
        .stdin(Redirection::Null)
        .stderr(Redirection::Null)
        .stdout(output.try_clone()?)
        .start()?;
    let status = wait(&job, timeout)?;
    if output.metadata()?.len() > 64 * 1024 * 1024 {
        return Err(Error::Io("oversized Git response".into()));
    }
    output.rewind()?;
    let mut text = String::new();
    output.read_to_string(&mut text)?;
    Ok((status.success(), text))
}

fn wait(job: &Job, timeout: Duration) -> Result<ExitStatus> {
    match job.wait_timeout(timeout) {
        Ok(Some(status)) => Ok(status),
        other => {
            let _ = job.kill();
            let _ = job.wait();
            other?;
            Err(Error::GitTimeout)
        }
    }
}

impl History for Git {
    fn resolve(&self, sha: &Sha) -> Result<()> {
        if run(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{}^{{commit}}", sha.as_str()),
        ])?
        .0
        {
            Ok(())
        } else {
            Err(Error::Unresolved(sha.as_str().into()))
        }
    }
    fn ancestor(&self, from: &Sha, to: &Sha) -> Result<bool> {
        Ok(run(&["merge-base", "--is-ancestor", from.as_str(), to.as_str()])?.0)
    }
    fn log(&self, from: &Sha, to: &Sha) -> Result<String> {
        let (ok, text) = run(&[
            "log",
            "--oneline",
            &format!("{}..{}", from.as_str(), to.as_str()),
        ])?;
        if ok { Ok(text) } else { Err(Error::Log) }
    }
    fn timestamp(&self, sha: &Sha) -> Result<i64> {
        let (ok, text) = run(&["show", "-s", "--format=%ct", sha.as_str()])?;
        if !ok {
            return Err(Error::CommitTime);
        }
        text.trim().parse().map_err(|_| Error::InvalidTime)
    }
}

fn isolated() -> Exec {
    Exec::cmd("git")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env(
            "GIT_ATTR_SOURCE",
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
        )
        .args([
            "--no-pager",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.attributesFile=/dev/null",
            "-c",
            "log.showSignature=false",
            "-c",
            "gpg.program=false",
            "-c",
            "gpg.openpgp.program=false",
            "-c",
            "gpg.ssh.program=false",
            "-c",
            "gpg.x509.program=false",
        ])
}

pub(crate) fn command() -> Result<Exec> {
    let (_, names) = capture(
        isolated().args([
            "config",
            "--null",
            "--name-only",
            "--get-regexp",
            r"^filter\..*\.(clean|process|required|smudge)$",
        ]),
        Duration::from_secs(10),
    )?;
    let mut git = isolated();
    for key in names.split_terminator('\0') {
        let value = if key.ends_with(".required") {
            "false"
        } else {
            ""
        };
        git = git.arg("-c").arg(format!("{key}={value}"));
    }
    Ok(git)
}

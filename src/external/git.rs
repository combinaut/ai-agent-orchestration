use std::io::{Read, Seek};
use std::process::{Command, Stdio};
use std::time::Duration;
use wait_timeout::ChildExt;

use crate::domain::reviews::{Error, History, Result, Sha};

pub(crate) struct Git;

fn run(args: &[&str]) -> Result<(bool, String)> {
    let mut output = tempfile::tempfile()?;
    let mut child = Command::new("git")
        .env_remove("GIT_CONFIG_COUNT")
        .env_remove("GIT_CONFIG_PARAMETERS")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_ATTR_SOURCE",
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
        )
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.attributesFile=/dev/null",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::from(output.try_clone()?))
        .spawn()?;
    let status = match child.wait_timeout(Duration::from_secs(30)) {
        Ok(Some(status)) => status,
        other => {
            let _ = child.kill();
            let _ = child.wait();
            other?;
            return Err("git timed out".into());
        }
    };
    output.rewind()?;
    let mut text = String::new();
    output.read_to_string(&mut text)?;
    Ok((status.success(), text))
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
            Err(Error::Invalid(format!(
                "git cannot resolve {}",
                sha.as_str()
            )))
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
        if ok {
            Ok(text)
        } else {
            Err("git log failed".into())
        }
    }
    fn timestamp(&self, sha: &Sha) -> Result<i64> {
        let (ok, text) = run(&["show", "-s", "--format=%ct", sha.as_str()])?;
        if !ok {
            return Err("git cannot read commit time".into());
        }
        text.trim()
            .parse()
            .map_err(|_| "invalid git commit time".into())
    }
}

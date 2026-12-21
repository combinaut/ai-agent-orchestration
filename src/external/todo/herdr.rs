use super::Config;
use crate::domain::todo::Error;
use serde_json::Value;
use std::{env, ffi::OsString, path::Path, process::Command};

pub(super) const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/coordinator");

pub(super) struct Herdr {
    bin: OsString,
    pub(super) python: OsString,
}

impl Herdr {
    pub(super) fn new(config: &Config) -> Self {
        let bin = env::var_os("HERDR_BIN_PATH")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| config.program("ORCH_HERDR_BIN", "herdr"));
        Self {
            bin,
            python: config.program("ORCH_PYTHON3", "python3"),
        }
    }

    fn pane(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.bin);
        cmd.arg("pane").args(args);
        cmd
    }

    pub(super) fn query(&self, args: &[&str]) -> Result<Value, Error> {
        let out = self
            .pane(args)
            .stderr(std::process::Stdio::inherit())
            .output()?;
        if !out.status.success() {
            return Err(Error::Child);
        }
        Ok(serde_json::from_slice(&out.stdout)?)
    }

    pub(super) fn close(pane: &str) -> Result<(), Error> {
        let status = Command::new(Path::new(ROOT).join("watchers/close-pane.sh"))
            .arg(pane)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Child)
        }
    }

    pub(super) fn finish(&self, pane: &str, title: &str, file: &Path) -> Result<(), Error> {
        let out = Command::new("/bin/bash")
            .args(["-c", r#"printf '%q %q %q' "$@" "#, "question"])
            .arg(&self.python)
            .arg(Path::new(ROOT).join("question-pane.py"))
            .arg(file)
            .output()?;
        if !out.status.success() {
            return Err(Error::Child);
        }
        let command = String::from_utf8_lossy(&out.stdout);
        if !self.pane(&["run", pane, &command]).status()?.success()
            || !self.pane(&["rename", pane, title]).status()?.success()
        {
            return Err(Error::Child);
        }
        Ok(())
    }
}

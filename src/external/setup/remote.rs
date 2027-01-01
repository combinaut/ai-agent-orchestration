use super::{
    apply::services::{self, Mode},
    service_home,
};
use crate::{external::publish, paths::Paths};
use std::{
    io,
    path::{Path, PathBuf},
};

const MAC: &str = include_str!("../../../coordinator/remote/service/remote.plist.template");
const LINUX: &str = include_str!("../../../coordinator/remote/service/remote.service.template");

pub(crate) struct Job {
    home: PathBuf,
    file: PathBuf,
    root: PathBuf,
}

impl Job {
    pub(crate) fn current() -> io::Result<Self> {
        let paths = Paths::from_env().map_err(io::Error::other)?;
        let home = paths.claude.home().to_owned();
        if !service_home::allows(&home) {
            return Err(io::Error::other("Run orch remote with your account HOME."));
        }
        let file = home.join(if cfg!(target_os = "macos") {
            "Library/LaunchAgents/orch.remote.plist"
        } else {
            ".config/systemd/user/orch.remote.service"
        });
        check(&file)?;
        Ok(Self {
            home,
            file,
            root: paths.orch.root().to_owned(),
        })
    }

    fn control(&self, mode: Mode) -> io::Result<()> {
        services::installed(&self.home, &self.file, mode).map_err(io::Error::other)
    }

    pub(crate) fn start(&self) -> io::Result<()> {
        self.start_at(&service_home::executable()?)
    }

    pub(crate) fn start_at(&self, exe: &Path) -> io::Result<()> {
        let path = std::env::var("PATH").map_err(io::Error::other)?;
        let text = render(exe, &self.root, &path, cfg!(target_os = "macos"))?;
        let old = publish::optional(&self.file)?;
        if text == old {
            return self.control(Mode::Register);
        }
        publish::write(&self.file, &text)?;
        if let Err(err) = self.control(Mode::Register) {
            if old.is_empty() {
                publish::remove_if_exists(&self.file)?;
            } else {
                publish::write(&self.file, &old)?;
            }
            return Err(err);
        }
        Ok(())
    }

    pub(crate) fn stop(&self) -> io::Result<()> {
        if self.file.try_exists()? {
            self.control(Mode::Stop)?;
            publish::remove_if_exists(&self.file)?;
        }
        Ok(())
    }
}

fn check(file: &Path) -> io::Result<()> {
    match file.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Ok(entry)
            if entry.is_file()
                && publish::read(file)?.lines().take(2).any(|s| {
                    matches!(
                        s,
                        "# Managed by orch remote" | "<!-- Managed by orch remote -->"
                    )
                }) =>
        {
            return Ok(());
        }
        _ => (),
    }
    Err(io::Error::other(format!(
        "Cannot replace {}",
        file.display()
    )))
}

fn render(exe: &Path, root: &Path, path: &str, mac: bool) -> io::Result<String> {
    let mut text = if mac { MAC } else { LINUX }.to_owned();
    for (token, value) in [
        ("@EXE@", exe.to_str()),
        ("@ROOT@", root.to_str()),
        ("@PATH@", Some(path)),
    ] {
        let value = value
            .filter(|s| {
                !s.chars().any(char::is_control) && !s.contains("@ROOT@") && !s.contains("@PATH@")
            })
            .ok_or_else(|| io::Error::other("Invalid service path"))?;
        let escaped = escape(value, token, mac);
        text = text.replace(token, &escaped);
    }
    Ok(text)
}

fn escape(value: &str, token: &str, mac: bool) -> String {
    if mac {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    } else {
        let s = value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        if token == "@EXE@" {
            s.replace('$', "$$")
        } else {
            s
        }
    }
}

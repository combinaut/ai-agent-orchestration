use super::{ENABLED, Folder, Instance, Job, PAUSED_PHONE, control, enabled};
use crate::external::remote::{instance, route, tailscale::control::Serve};
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

pub(super) fn resume(folder: &Folder) -> io::Result<()> {
    if !enabled(folder)? && folder.identity(PAUSED_PHONE)?.is_some() {
        fs::rename(folder.path(PAUSED_PHONE), folder.path(ENABLED))?;
    }
    Ok(())
}

pub(crate) struct Pause {
    pending: &'static str,
    folder: Folder,
    job: Job,
    _control: File,
}

impl Pause {
    pub(crate) fn update(state: PathBuf) -> io::Result<Option<Self>> {
        Self::begin(state, PAUSED_PHONE).map_err(|_| {
            io::Error::other("Could not stop the remote app for the update. Check orch remote status before retrying.")
        })
    }

    fn begin(state: PathBuf, pending: &'static str) -> io::Result<Option<Self>> {
        if !state.join(ENABLED).try_exists()?
            && !state.join(super::UNREGISTER).try_exists()?
            && !state.join(PAUSED_PHONE).try_exists()?
        {
            return Ok(None);
        }
        let folder = Folder::open(state)?;
        let lock = control(&folder)?;
        resume(&folder)?;
        let active = enabled(&folder)?;
        let job = Job::current()?;
        let pause = Self {
            pending,
            folder,
            job,
            _control: lock,
        };
        if !active {
            super::super::commands::finish_off(&pause.folder)?;
            return Ok(None);
        }
        fs::rename(pause.folder.path(ENABLED), pause.folder.path(pending))?;
        if let Err(error) = pause.job.stop().and_then(|()| pause.end()) {
            pause.enable()?;
            pause.job.start()?;
            return Err(error);
        }
        Ok(Some(pause))
    }

    fn end(&self) -> io::Result<()> {
        instance::end(&self.folder)?;
        let _guard = Instance::take(&self.folder)?
            .ok_or_else(|| io::Error::other("Remote is still running"))?;
        route::recover(&self.folder, &Serve)
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        crate::external::publish::remove_if_exists(&self.folder.path(self.pending))
    }

    pub(crate) fn enable(&self) -> io::Result<()> {
        fs::rename(self.folder.path(self.pending), self.folder.path(ENABLED))
    }

    pub(crate) fn rollback(self, launcher: &Path, error: io::Error) -> io::Error {
        match self.enable().and_then(|()| self.job.start_at(launcher)) {
            Ok(()) => error,
            Err(_) => io::Error::other(format!(
                "{error}. To restart the remote app, run orch remote on."
            )),
        }
    }
}

pub(crate) fn uninstall(state: PathBuf) -> io::Result<()> {
    if let Some(pause) = Pause::begin(state, super::UNREGISTER)? {
        pause.finish()?;
    }
    Ok(())
}

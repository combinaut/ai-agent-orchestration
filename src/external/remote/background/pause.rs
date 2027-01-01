use super::{ENABLED, Folder, Instance, Job, control, enabled};
use crate::external::remote::{instance, route, tailscale::control::Serve};
use std::{
    fs::{self, File},
    io,
    path::PathBuf,
};

pub(crate) struct Pause {
    folder: Folder,
    job: Job,
    _control: File,
}

impl Pause {
    pub(crate) fn begin(state: PathBuf) -> io::Result<Option<Self>> {
        if !state.join(ENABLED).try_exists()? && !state.join("unregister").try_exists()? {
            return Ok(None);
        }
        let folder = Folder::open(state)?;
        let lock = control(&folder)?;
        let active = enabled(&folder)?;
        let job = Job::current()?;
        let pause = Self {
            folder,
            job,
            _control: lock,
        };
        if !active {
            super::disable(&pause.folder)?;
            pause.end()?;
            return Ok(None);
        }
        fs::rename(pause.folder.path(ENABLED), pause.folder.path("unregister"))?;
        if let Err(error) = pause.job.stop().and_then(|()| pause.end()) {
            return Err(pause.rollback(error));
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
        crate::external::publish::remove_if_exists(&self.folder.path("unregister"))
    }

    pub(crate) fn enable(&self) -> io::Result<()> {
        fs::rename(self.folder.path("unregister"), self.folder.path(ENABLED))
    }

    pub(crate) fn rollback(self, error: io::Error) -> io::Error {
        match self.enable().and_then(|()| self.job.start()) {
            Ok(()) => error,
            Err(restore) => io::Error::other(format!(
                "{error}. Cannot restart the phone app: {restore}. Run orch remote on."
            )),
        }
    }
}

pub(crate) fn uninstall(state: PathBuf) -> io::Result<()> {
    if let Some(pause) = Pause::begin(state)? {
        pause.finish()?;
    }
    Ok(())
}

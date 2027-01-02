use super::{
    devices::DeviceFile,
    folder::Folder,
    instance::Instance,
    route::Route,
    site::Site,
    tailscale::{Status, control::status},
};
use crate::external::{publish::remove_if_exists, setup::remote::Job, update::PAUSED_PHONE};
use serde::{Deserialize, Serialize};
use std::{fs::File, io, path::PathBuf};

mod daemon;
pub(crate) use daemon::run;
mod monitor;
mod pause;
pub(crate) use pause::{Pause, uninstall};

pub(super) const UNREGISTER: &str = "unregister";
const ENABLED: &str = "background.json";
pub(super) const APPROVED: &str = "approved.json";
const HEALTH: &str = "health";
const FAULT: &str = "last-fault";

#[derive(Serialize, Deserialize)]
struct Config {
    host: String,
    login: String,
    previous: Option<String>,
}

pub(super) fn remember(folder: &Folder, site: &Site, approved: &Route) -> io::Result<()> {
    let previous = match approved {
        Route::Free => None,
        Route::Private(url) => Some(url.clone()),
        Route::Live(_) => return Err(super::route::unknown()),
    };
    let config = Config {
        host: site.host.clone(),
        login: site.login.clone().ok_or_else(super::route::unknown)?,
        previous,
    };
    folder.replace(APPROVED, &serde_json::to_vec(&config)?)
}

fn config(folder: &Folder) -> io::Result<Config> {
    let saved = DeviceFile::of_any_host(folder.clone())
        .host()
        .map_err(io::Error::other)?;
    if let Some(bytes) = folder.read(APPROVED, 4096)? {
        let config: Config = serde_json::from_slice(&bytes)?;
        if config.host == saved {
            return Ok(config);
        }
    }
    if !saved.is_empty()
        && let Status::Ready(id) = status()?
        && id.host == saved
        && id.https
    {
        return Ok(Config {
            host: id.host,
            login: id.login,
            previous: None,
        });
    }
    Err(io::Error::other(
        "Run orch remote to set up your device first.",
    ))
}

pub(super) fn enabled(folder: &Folder) -> io::Result<bool> {
    Ok(folder.identity(ENABLED)?.is_some())
}

pub(super) fn control(folder: &Folder) -> io::Result<File> {
    let lock = folder.open_or_create("service.lock")?;
    lock.try_lock()
        .map_err(|_| io::Error::other("Another remote service change is running."))?;
    Ok(lock)
}

pub(crate) fn on(state: PathBuf, restart: bool) -> io::Result<()> {
    let folder = Folder::open(state)?;
    let _control = control(&folder)?;
    super::commands::recover_lock_out(&folder)?;
    if folder.identity(UNREGISTER)?.is_some() {
        super::commands::finish_off(&folder)?;
    }
    if !restart {
        pause::resume(&folder)?;
    }
    let active = enabled(&folder)?;
    if !active && restart {
        return Ok(());
    }
    if active && !restart && super::instance::running(&folder)? {
        return Ok(());
    }
    let job = Job::current()?;
    if !active {
        let _guard = Instance::take(&folder)?
            .ok_or_else(|| io::Error::other("Press k in the open guide to keep sharing."))?;
        let config = config(&folder)?;
        folder.replace(HEALTH, b"Starting")?;
        folder.replace(ENABLED, &serde_json::to_vec(&config)?)?;
    }
    if let Err(error) = job.start() {
        if !active {
            remove_if_exists(&folder.path(ENABLED))?;
        }
        return Err(error);
    }
    Ok(())
}

pub(super) fn disable(folder: &Folder) -> io::Result<()> {
    let pending = folder.path(UNREGISTER);
    if enabled(folder)? {
        std::fs::rename(folder.path(ENABLED), &pending)?;
    } else if folder.path(PAUSED_PHONE).try_exists()? {
        std::fs::rename(folder.path(PAUSED_PHONE), &pending)?;
    }
    Ok(())
}

pub(super) fn unregister(folder: &Folder) -> io::Result<bool> {
    let pending = folder.path(UNREGISTER);
    if !pending.try_exists()? {
        return Ok(false);
    }
    Job::current()?.stop()?;
    remove_if_exists(&pending)?;
    Ok(true)
}

pub(crate) fn summary(state: PathBuf) -> io::Result<String> {
    let folder = Folder::open(state)?;
    let running = super::instance::running(&folder)?;
    let background = enabled(&folder)?;
    let health = read(&folder, HEALTH)?;
    let mode = match (background, running, health.as_str()) {
        (true, true, "Ready") => "on in the background".to_owned(),
        (true, true, "Starting") => "waiting for Tailscale".into(),
        (true, true, _) => format!("unavailable. {health}"),
        (true, false, _) => "enabled but not running. Run orch remote on.".into(),
        (false, true, _) => "on in a window".into(),
        (false, false, _) if folder.path(PAUSED_PHONE).try_exists()? => {
            "off because of an update. Run orch remote on to turn it back on.".into()
        }
        (false, false, _) => "off".into(),
    };
    let fault = read(&folder, FAULT)?;
    let fault = if fault.is_empty() { "None" } else { &fault };
    let file = DeviceFile::of_any_host(folder);
    let host = file.host().map_err(io::Error::other)?;
    let address = if host.is_empty() {
        "Not set up".into()
    } else {
        format!("https://{host}")
    };
    Ok(format!(
        "Remote is {mode}\nAddress: {address}\nLast fault: {fault}"
    ))
}

fn read(folder: &Folder, name: &str) -> io::Result<String> {
    let bytes = folder.read(name, 4096)?.unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(super) fn problem(folder: &Folder) -> io::Result<Option<String>> {
    let health = read(folder, HEALTH)?;
    Ok((health != "Ready").then_some(health))
}

pub(super) fn warning(folder: &Folder) -> io::Result<Option<String>> {
    Ok(problem(folder)?.map(|health| {
        format!("{health}\nThe background service will retry. Press q to close this window.")
    }))
}

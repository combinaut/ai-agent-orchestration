use super::{Offer, identity, installation, locks, state};
use crate::external::popup::now;
use serde_json::json;
use std::{fs, io, path::Path};

const INTERVAL: f64 = 900.;

enum Entry {
    Expired,
    Fresh(Option<Offer>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fetch {
    SkipBusy,
    Wait,
}

pub(super) fn offer(id: &str, seconds: u64, fetch: Fetch) -> io::Result<Option<Offer>> {
    let dir = state::home_folder()?;
    let path = dir.join("update-check.json");
    if let Entry::Fresh(offer) = read(&path, id)?
        && (offer.is_some() || fetch == Fetch::SkipBusy)
    {
        return Ok(offer);
    }
    let install = installation()?;
    fs::create_dir_all(&dir)?;
    let lock = match fetch {
        Fetch::Wait => {
            locks::wait(&dir, "update-fetch.lock", locks::CHECK_WAIT).map_err(locks::busy)
        }
        Fetch::SkipBusy => locks::try_lock(&dir, "update-fetch.lock"),
    };
    let Some(_fetch) = available(lock, fetch)? else {
        return Ok(None);
    };
    if let Entry::Fresh(offer) = read(&path, id)? {
        return Ok(offer);
    }
    if identity()? != id {
        return Ok(None);
    }
    let Some(_check) = available(locks::check(&locks::folder()?), fetch)? else {
        return Ok(None);
    };
    let mut entry = json!({ "identity": id, "checked_at": now(), "offer": null });
    state::write(&path, &entry)?;
    let offer = install.offer(seconds)?;
    entry["offer"] = serde_json::to_value(&offer)?;
    state::write(&path, &entry)?;
    Ok(Some(offer))
}

fn available(lock: io::Result<fs::File>, fetch: Fetch) -> io::Result<Option<fs::File>> {
    match lock {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock && fetch == Fetch::SkipBusy => Ok(None),
        result => result.map(Some).map_err(locks::busy),
    }
}

fn read(path: &Path, id: &str) -> io::Result<Entry> {
    let mut entry = state::read(path);
    if !state::recent(&entry["checked_at"], INTERVAL) {
        return Ok(Entry::Expired);
    }
    let offer = if entry["identity"] == id {
        serde_json::from_value(entry["offer"].take())?
    } else {
        None
    };
    Ok(Entry::Fresh(offer))
}

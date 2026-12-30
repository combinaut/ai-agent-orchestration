use super::{
    CHECK_INTERVAL, Installation, Offer, Release, identity, installation, locks, release, state,
};
use crate::external::popup::now;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

const MAX_OFFERS: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fetch {
    SkipBusy,
    Wait,
}

impl Fetch {
    fn check(self) -> io::Result<Option<fs::File>> {
        available(
            locks::check_with_wait(&locks::folder()?, self.timeout()),
            self,
        )
    }

    fn timeout(self) -> std::time::Duration {
        match self {
            Self::Wait => locks::CHECK_WAIT,
            Self::SkipBusy => std::time::Duration::ZERO,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    checked_at: f64,
    latest: Result<Release, String>,
    offers: BTreeMap<String, Result<CachedOffer, String>>,
}

#[derive(Deserialize, Serialize)]
struct CachedOffer {
    tag: Option<String>,
    #[serde(default)]
    manual: bool,
    notice: Option<String>,
}

impl CachedOffer {
    fn from_offer(offer: &Offer) -> Self {
        Self {
            tag: offer
                .release
                .as_ref()
                .map(|release| release.tag_name.clone()),
            manual: offer.manual,
            notice: offer.notice.clone(),
        }
    }

    fn to_offer(&self, latest: Option<&Release>) -> Offer {
        let release = self.tag.as_ref().map(|tag| {
            latest
                .filter(|latest| latest.tag_name == *tag)
                .cloned()
                .unwrap_or_else(|| Release::from_version(tag.strip_prefix('v').unwrap_or(tag)))
        });
        Offer {
            release,
            manual: self.manual,
            notice: self.notice.clone(),
        }
    }
}

impl Snapshot {
    fn read(path: &Path) -> Option<Self> {
        let snapshot: Self = serde_json::from_value(state::read(path)).ok()?;
        (0.0..CHECK_INTERVAL)
            .contains(&(now() - snapshot.checked_at))
            .then_some(snapshot)
    }

    fn fetch(path: &Path, seconds: u64) -> io::Result<Self> {
        let mut snapshot = Self {
            checked_at: now(),
            latest: Err("The release fetch was interrupted.".into()),
            offers: BTreeMap::new(),
        };
        state::write(path, &snapshot)?;
        snapshot.latest = release::latest(seconds).map_err(|e| e.to_string());
        state::write(path, &snapshot)?;
        Ok(snapshot)
    }

    fn offer(&self, key: &str, fetch: Fetch) -> Option<io::Result<Option<Offer>>> {
        self.offers.get(key).map(|result| match result {
            Ok(offer) => Ok(Some(offer.to_offer(self.latest.as_ref().ok()))),
            Err(_) if fetch == Fetch::SkipBusy => Ok(None),
            Err(e) => Err(io::Error::other(e.clone())),
        })
    }

    fn check(
        mut self,
        path: &Path,
        key: String,
        install: &Installation,
        seconds: u64,
    ) -> io::Result<Option<Offer>> {
        let latest = self.latest.clone().map_err(io::Error::other);
        let offer = install.offer_from(latest, seconds, false);
        if self.offers.len() < MAX_OFFERS {
            let cached = offer
                .as_ref()
                .map(CachedOffer::from_offer)
                .map_err(ToString::to_string);
            self.offers.insert(key, cached);
            state::write(path, &self)?;
        }
        offer.map(Some)
    }
}

pub(super) fn offer(id: &str, seconds: u64, fetch: Fetch) -> io::Result<Option<Offer>> {
    let dir = state::home_folder()?;
    let path = dir.join("update-check.json");
    let key = URL_SAFE_NO_PAD.encode(Sha256::digest(id));
    if let Some(cached) = Snapshot::read(&path).and_then(|snapshot| snapshot.offer(&key, fetch)) {
        return cached;
    }
    let install = installation()?;
    fs::create_dir_all(&dir)?;
    let Some(_fetch) = available(locks::fetch(&dir, fetch.timeout()), fetch)? else {
        return Ok(None);
    };
    let snapshot = Snapshot::read(&path);
    if let Some(cached) = snapshot
        .as_ref()
        .and_then(|snapshot| snapshot.offer(&key, fetch))
    {
        return cached;
    }
    if identity()? != id {
        return Err(io::Error::other(
            "Installation changed while checking for updates.",
        ));
    }
    let Some(_check) = fetch.check()? else {
        return Ok(None);
    };
    let snapshot = match snapshot {
        Some(snapshot) => snapshot,
        None => Snapshot::fetch(&path, seconds)?,
    };
    snapshot.check(&path, key, &install, seconds)
}

fn available(lock: io::Result<fs::File>, fetch: Fetch) -> io::Result<Option<fs::File>> {
    match lock {
        Err(e) if e.kind() == io::ErrorKind::WouldBlock && fetch == Fetch::SkipBusy => Ok(None),
        result => result.map(Some),
    }
}

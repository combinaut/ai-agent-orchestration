use super::{CURRENT, Installation, Method, Release, brew, release};
use std::io;

#[derive(Default)]
pub(crate) struct Offer {
    pub(crate) release: Option<Release>,
    pub(crate) notice: Option<String>,
}

impl Offer {
    pub(crate) fn summary(&self, shown: usize) -> String {
        match (&self.release, &self.notice) {
            (Some(release), Some(notice))
                if release.version() == crate::domain::update::CURRENT =>
            {
                notice.clone()
            }
            (Some(release), Some(notice)) => format!("{}\n{notice}", release.summary(shown)),
            (Some(release), None) => release.summary(shown),
            (None, Some(notice)) => notice.clone(),
            (None, None) => CURRENT.into(),
        }
    }
}

impl Installation {
    pub(super) fn offer(&self, seconds: u64, applying: bool) -> io::Result<Offer> {
        let mut offer = self.offer_from(release::latest(seconds), seconds, applying)?;
        if offer.release.is_none() {
            offer.release = super::installed::refresh()?;
            if offer.release.is_some() {
                offer.notice =
                    Some("Skills and hooks need a refresh. Run orch update apply.".into());
            }
        }
        Ok(offer)
    }

    pub(super) fn offer_from(
        &self,
        latest: io::Result<Release>,
        seconds: u64,
        applying: bool,
    ) -> io::Result<Offer> {
        let latest = latest.and_then(|release| Ok(release.newer()?.then_some(release)));
        match self.kind {
            Method::Brew if matches!(latest, Ok(None)) => Ok(Offer::default()),
            Method::Brew => brew::offer(
                self.root.as_deref(),
                latest.ok().flatten(),
                seconds,
                applying,
            ),
            Method::Direct => Ok(Offer {
                release: latest?,
                notice: None,
            }),
        }
    }
}

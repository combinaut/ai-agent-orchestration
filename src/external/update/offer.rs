use super::{CURRENT, Installation, Method, Release, brew, release};
use std::io;

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Offer {
    pub(crate) release: Option<Release>,
    pub(crate) notice: Option<String>,
}

impl Offer {
    pub(crate) fn summary(&self, shown: usize) -> String {
        match (&self.release, &self.notice) {
            (Some(release), Some(notice)) => format!("{}\n{notice}", release.summary(shown)),
            (Some(release), None) => release.summary(shown),
            (None, Some(notice)) => notice.clone(),
            (None, None) => CURRENT.into(),
        }
    }
}

impl Installation {
    pub(super) fn offer(&self, seconds: u64) -> io::Result<Offer> {
        let latest = release::latest(seconds);
        match self.kind {
            Method::Brew => brew::offer(self.root.as_deref(), latest.ok().flatten(), seconds),
            Method::Direct => Ok(Offer {
                release: latest?,
                notice: None,
            }),
        }
    }
}

use super::{CURRENT, Installation, Method, Release, brew, installed, release};
use std::io;

#[derive(Default)]
pub(crate) struct Offer {
    pub(crate) release: Option<Release>,
    pub(crate) manual: bool,
    pub(crate) notice: Option<String>,
}

impl Offer {
    pub(super) fn refresh(release: Release) -> Self {
        Self {
            release: Some(release),
            manual: false,
            notice: Some("Skills and hooks need a refresh. Run orch update apply.".into()),
        }
    }

    pub(super) fn with_refresh(mut self) -> io::Result<Self> {
        use crate::domain::doctor::Remedy;
        let mut manual = Vec::new();
        for check in installed::checks()?.into_iter().filter(|c| !c.result.ok) {
            match check.result.remedy {
                Remedy::Refresh if self.release.is_none() => {
                    self = Self::refresh(Release::from_version(crate::domain::update::CURRENT));
                }
                Remedy::Refresh => (),
                Remedy::Manual => manual.push(check.result.message),
            }
        }
        if !manual.is_empty() {
            self.manual = true;
            manual.extend(self.notice);
            self.notice = Some(manual.join("\n"));
        }
        let paused = super::locks::folder()?
            .join("remote")
            .join(super::PAUSED_PHONE);
        if paused.is_file() {
            let notice = if cfg!(feature = "remote") {
                "The remote app is off because of an update. Run orch remote on to turn it back on."
            } else {
                "The remote app is off because of an update. Install a build with remote support, then run orch remote on."
            };
            let mut lines = vec![notice.to_owned()];
            lines.extend(self.notice);
            self.notice = Some(lines.join("\n"));
        }
        Ok(self)
    }

    pub(crate) fn summary(&self) -> String {
        match (&self.release, &self.notice) {
            (Some(release), Some(notice))
                if release.version() == crate::domain::update::CURRENT =>
            {
                notice.clone()
            }
            (Some(release), notice) => release.summary(notice.as_deref()),
            (None, Some(notice)) => notice.clone(),
            (None, None) => CURRENT.into(),
        }
    }
}

impl Installation {
    pub(super) fn offer(&self, seconds: u64, applying: bool) -> io::Result<Offer> {
        self.release_offer(seconds, applying)?.with_refresh()
    }

    pub(super) fn release_offer(&self, seconds: u64, applying: bool) -> io::Result<Offer> {
        if let Some(release) = installed::pending()? {
            return Ok(Offer::refresh(release));
        }
        self.offer_from(release::latest(seconds), seconds, applying)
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
                manual: false,
                notice: None,
            }),
        }
    }
}

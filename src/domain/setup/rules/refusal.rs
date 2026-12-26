use super::{Entry, Facts};
use crate::domain::setup::Herdr;

impl Facts {
    pub(crate) fn locked(pid: u32) -> String {
        format!("another installer is running (pid {pid}). Run this again when it ends.")
    }
    pub(in crate::domain::setup) fn refusal(&self) -> Option<String> {
        if self.links_only && self.manifest.is_none() {
            return Some("--links-only needs an existing install".into());
        }
        if let Some(pid) = self.lock {
            return Some(Self::locked(pid));
        }
        if let Some(reason) = self.checkout.refusal() {
            return Some(reason.into());
        }
        if !self.links_only && self.settings.herdr {
            if let Some(reason) = self.herdr_refusal() {
                return Some(reason);
            }
            if let Some(p) = &self.integration.font
                && matches!(self.entries.get(p), Some(Entry::Link { .. }))
            {
                return Some(format!("font is a symlink: {}", p.display()));
            }
        }
        super::codex_rules::refusal(self).or_else(|| super::super::hooks::refusal(self))
    }

    pub(in crate::domain::setup) fn herdr_refusal(&self) -> Option<String> {
        let Herdr::Foreign(bin, version) = &self.integration.herdr else {
            return None;
        };
        Some(format!(
            "Herdr at {} reports {version}. Setup needs 0.9 or newer, the sidebar needs 0.9.5 or newer. Run {} update && orch setup --env herdr",
            bin.display(),
            crate::domain::setup::quote(bin)
        ))
    }
}

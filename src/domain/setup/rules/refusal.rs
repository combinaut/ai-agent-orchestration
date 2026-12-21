use super::{Entry, Facts};
use crate::domain::setup::Herdr;

impl Facts {
    pub(in crate::domain::setup) fn refusal(&self) -> Option<String> {
        if self.links_only && self.manifest.is_none() {
            return Some("--links-only needs an existing install".into());
        }
        if let Some(pid) = self.lock {
            return Some(format!("another install.sh is running (pid {pid})"));
        }
        if let Some(reason) = self.checkout.refusal() {
            return Some(reason.into());
        }
        if !self.links_only && self.settings.herdr {
            if self.integration.herdr == Herdr::Foreign {
                return Some("unsupported Herdr outside the managed bin".into());
            }
            if let Some(p) = &self.integration.font
                && matches!(self.entries.get(p), Some(Entry::Link { .. }))
            {
                return Some(format!("font is a symlink: {}", p.display()));
            }
        }
        None
    }
}

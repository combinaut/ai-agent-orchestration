use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use super::{Action, config};

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Checkout {
    #[default]
    Current,
    Missing,
    Behind,
    Dirty,
    Unpublished,
    NoUpstream,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum System {
    Mac,
    #[default]
    Linux,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Herdr {
    #[default]
    Current,
    Install,
    Foreign,
    Older,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Sidebar {
    #[default]
    Unavailable,
    Ready,
    ManagedRadar,
}

#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) units: Units,
    pub(crate) integration: Integration,
    pub(crate) instructions: Instructions,
    pub(crate) inventory: Inventory,
    pub(crate) layout: Layout,
    pub(crate) checkout: Checkout,
    pub(crate) links_only: bool,
    pub(crate) settings: config::Settings,
    pub(crate) entries: BTreeMap<PathBuf, Entry>,
    pub(crate) shared_skills_alias: bool,
    pub(crate) manifest: Option<BTreeSet<PathBuf>>,
    pub(crate) lock: Option<u32>,
}

#[derive(Default)]
pub(crate) struct Layout {
    pub(crate) home: PathBuf,
    pub(crate) repo: PathBuf,
    pub(crate) codex: PathBuf,
    pub(crate) system: System,
}

#[derive(Default)]
pub(crate) struct Inventory {
    pub(crate) sources: Vec<(Destination, PathBuf)>,
    pub(crate) skills: Vec<String>,
    pub(crate) tracked: BTreeSet<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Instructions {
    pub(crate) snippet: String,
    pub(crate) unsafe_rules: BTreeSet<PathBuf>,
    pub(crate) rules: BTreeMap<PathBuf, String>,
}

#[derive(Default)]
pub(crate) struct Integration {
    pub(crate) herdr: Herdr,
    pub(crate) plugins: BTreeMap<String, String>,
    pub(crate) sidebar: Sidebar,
    pub(crate) font: Option<PathBuf>,
    pub(crate) chrome: Option<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Units {
    pub(crate) service_dir: PathBuf,
    pub(crate) templates: BTreeMap<PathBuf, String>,
    pub(crate) services: BTreeMap<PathBuf, bool>,
    pub(crate) revision: String,
    pub(crate) migration_pending: bool,
    pub(crate) legacy_scan: bool,
}

#[derive(Debug)]
pub(crate) enum Destination {
    Claude,
    Bin,
    Agy(PathBuf),
}

#[derive(Debug)]
pub(crate) enum Entry {
    File(String),
    Directory,
    Link {
        target: PathBuf,
        resolved: Option<PathBuf>,
        content: Option<String>,
    },
}

impl Checkout {
    pub(crate) fn refusal(&self) -> Option<&'static str> {
        match self {
            Self::Dirty => Some("clone has local changes"),
            Self::Unpublished => Some("clone has commits not on origin"),
            Self::NoUpstream => Some("clone needs an upstream on origin"),
            _ => None,
        }
    }
}

impl Inventory {
    pub(crate) fn removed(&self, repo: &Path, target: &Path) -> bool {
        target
            .strip_prefix(repo)
            .is_ok_and(|path| !self.tracked.contains(path))
    }
}

impl Layout {
    pub(crate) fn runtime_dirs(&self) -> [PathBuf; 4] {
        [
            "heavy-slots",
            "context-usage",
            "coordinator/watchers/bindings",
            "coordinator/watchers/prod-context",
        ]
        .map(|p| self.claude().join(p))
    }

    pub(crate) fn claude(&self) -> PathBuf {
        self.home.join(".claude")
    }

    pub(crate) fn plugin(&self) -> PathBuf {
        self.home
            .join(".gemini/config/plugins/ai-agent-orchestration")
    }
}

impl Facts {
    pub(super) fn content(&self, p: &Path) -> Option<&str> {
        match self.entries.get(p)? {
            Entry::File(s)
            | Entry::Link {
                content: Some(s), ..
            } => Some(s),
            _ => None,
        }
    }

    pub(super) fn write_with_backup(&self, p: PathBuf, actions: &mut Vec<Action>) {
        if self.entries.contains_key(&p) {
            actions.push(Action::Backup(p.clone()));
        }
        actions.push(Action::Write(p));
    }

    pub(super) fn refusal(&self) -> Option<String> {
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

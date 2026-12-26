use super::{Action, WatcherHome, config};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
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
    Foreign(PathBuf, String),
    Older,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Sidebar {
    #[default]
    Unavailable,
    Ready,
    ManagedRadar,
    LocalRadar,
    GithubRadar,
}

#[derive(Default)]
pub(crate) struct Facts {
    pub(crate) switching: bool,
    pub(crate) relocation: Vec<(PathBuf, PathBuf)>,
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
    pub(crate) executable: PathBuf,
    pub(crate) orch: PathBuf,
    pub(crate) home: PathBuf,
    pub(crate) repo: PathBuf,
    pub(crate) codex: PathBuf,
    pub(crate) claude_config: Option<PathBuf>,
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
    pub(crate) shared_claude: bool,
    pub(crate) shared_personal: bool,
    pub(crate) rules: BTreeMap<PathBuf, String>,
}

#[derive(Default)]
pub(crate) struct Integration {
    pub(crate) claude_version: Option<semver::Version>,
    pub(crate) keys: Option<(PathBuf, String)>,
    pub(crate) herdr: Herdr,
    pub(crate) herdr_hooks: Vec<super::HerdrHook>,
    pub(crate) plugins: BTreeMap<String, String>,
    pub(crate) sidebar: Sidebar,
    pub(crate) retry_sidebar: bool,
    pub(crate) font: Option<PathBuf>,
    pub(crate) host_needs_mode: bool,
    pub(crate) host: Option<super::pr_tabs::Registration>,
    pub(crate) chrome: Option<PathBuf>,
}

#[derive(Default)]
pub(crate) struct Units {
    pub(crate) watcher_home: WatcherHome,
    pub(crate) herdr_missing: bool,
    pub(crate) service_dir: PathBuf,
    pub(crate) templates: BTreeMap<PathBuf, String>,
    pub(crate) services: BTreeMap<PathBuf, bool>,
    pub(crate) revision: String,
    pub(crate) migration_pending: bool,
    pub(crate) legacy_jobs: Vec<String>,
    pub(crate) copy_state: bool,
    pub(crate) legacy_repo: Option<PathBuf>,
}

impl Units {
    pub(crate) fn home_mismatch(&self) -> bool {
        self.watcher_home == WatcherHome::Foreign
    }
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
    pub(crate) fn manifest(&self) -> PathBuf {
        self.orch.join("setup/links")
    }
    pub(crate) fn runtime_dirs(&self) -> [PathBuf; 4] {
        ["slots", "context-usage", "bindings", "watchers"].map(|p| self.orch.join("state").join(p))
    }

    pub(crate) fn claude(&self) -> PathBuf {
        self.home.join(".claude")
    }

    pub(crate) fn claude_settings(&self) -> PathBuf {
        self.claude_config
            .clone()
            .unwrap_or_else(|| self.claude())
            .join("settings.json")
    }
    pub(crate) fn plugin(&self) -> PathBuf {
        self.home
            .join(".gemini/config/plugins/ai-agent-orchestration")
    }
}

impl Facts {
    pub(crate) fn content(&self, p: &Path) -> Option<&str> {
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
}

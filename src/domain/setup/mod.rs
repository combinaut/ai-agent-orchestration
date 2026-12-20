use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, io,
    path::{Path, PathBuf},
};

pub(crate) mod config;
mod hooks;
mod links;
mod rules;
mod services;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("REFUSED: {0}")]
    Refused(String),
    #[error("{0}: {1}")]
    Read(PathBuf, #[source] io::Error),
    #[error("{0}")]
    Probe(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Clone(PathBuf),
    Update(PathBuf),
    Directory(PathBuf),
    Link(PathBuf, PathBuf),
    Backup(PathBuf),
    Move(PathBuf, PathBuf),
    Remove(PathBuf),
    Write(PathBuf),
    Merge(PathBuf, hooks::Change),
    Plugin(PathBuf),
    UnlinkPlugin(String),
    RetireRadar,
    Register(PathBuf),
    Restart(PathBuf),
    Stop(PathBuf),
    Refuse(String),
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, path) = match self {
            Self::Clone(p) => ("clone", p),
            Self::Update(p) => ("update", p),
            Self::Directory(p) => ("mkdir", p),
            Self::Backup(p) => ("backup", p),
            Self::Remove(p) => ("remove", p),
            Self::Write(p) => ("write", p),
            Self::UnlinkPlugin(id) => return write!(f, "unlink-plugin\t{id}"),
            Self::Plugin(p) => ("link-plugin", p),
            Self::RetireRadar => {
                return f.write_str("unlink-plugin-after-sidebar-start\thhdebb.herdr-radar");
            }
            Self::Register(p) => ("register", p),
            Self::Restart(p) => ("restart", p),
            Self::Stop(p) => ("stop", p),
            Self::Link(p, to) => return write!(f, "link\t{}\t{}", p.display(), to.display()),
            Self::Move(p, to) => return write!(f, "move\t{}\t{}", p.display(), to.display()),
            Self::Merge(p, change) => return write!(f, "merge\t{}\t{change}", p.display()),
            Self::Refuse(reason) => return write!(f, "refuse\t{reason}"),
        };
        write!(f, "{name}\t{}", path.display())
    }
}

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
    fn content(&self, p: &Path) -> Option<&str> {
        match self.entries.get(p)? {
            Entry::File(s)
            | Entry::Link {
                content: Some(s), ..
            } => Some(s),
            _ => None,
        }
    }

    fn write_with_backup(&self, p: PathBuf, actions: &mut Vec<Action>) {
        if self.entries.contains_key(&p) {
            actions.push(Action::Backup(p.clone()));
        }
        actions.push(Action::Write(p));
    }

    fn refusal(&self) -> Option<String> {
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

fn plugin(facts: &Facts, name: &str, actions: &mut Vec<Action>) {
    let id = format!("combinaut.{name}");
    let path = facts.layout.repo.join(format!("env/herdr/{name}-plugin"));
    let enabled = !facts.settings.disabled.contains(name);
    if let Some(source) = facts.integration.plugins.get(&id) {
        if enabled && source == &format!("local:{}", path.display()) {
            return;
        }
        actions.push(Action::UnlinkPlugin(id));
    }
    if enabled {
        actions.push(Action::Plugin(path));
    }
}

fn environment(facts: &Facts, actions: &mut Vec<Action>) {
    if !facts.settings.herdr {
        return;
    }
    if facts.integration.herdr == Herdr::Install {
        actions.push(Action::Write(facts.layout.home.join(".local/bin/herdr")));
    }
    for name in ["todo", "settings", "usage", "update", "quota", "agents"] {
        if name == "agents" && facts.integration.sidebar == Sidebar::Unavailable {
            continue;
        }
        plugin(facts, name, actions);
    }
    if facts.integration.sidebar == Sidebar::ManagedRadar {
        actions.push(Action::RetireRadar);
    }
    if let Some(path) = &facts.integration.font {
        actions.push(Action::Write(path.clone()));
    }
}

pub(crate) fn plan(facts: &Facts) -> Vec<Action> {
    if let Some(reason) = facts.refusal() {
        return vec![Action::Refuse(reason)];
    }
    let mut actions = Vec::new();
    match facts.checkout {
        Checkout::Missing => actions.push(Action::Clone(facts.layout.repo.clone())),
        Checkout::Behind => actions.push(Action::Update(facts.layout.repo.clone())),
        _ => (),
    }
    links::sync(facts, &mut actions);
    if !facts.links_only {
        facts.settings.plan(facts, &mut actions);
        hooks::merge(facts, &mut actions);
        environment(facts, &mut actions);
        services::sync(facts, &mut actions);
    }
    rules::sync(facts, &mut actions);
    actions
}

pub(crate) use links::targets;

#[cfg(test)]
mod tests;

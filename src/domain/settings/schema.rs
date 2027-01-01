use super::catalog::{GENERAL, OPERATIONS, REMOTE};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Scope {
    Global,
    Shared,
    Repo,
    Personal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Text,
    Path,
    Effort,
    Reasoning,
    Stay,
    Boolean,
    Integer,
    Number,
    List(char),
    Paths,
    Providers,
    Tiers,
    Blocks,
    Rules,
}

#[derive(Debug)]
pub(crate) struct Setting {
    pub key: &'static str,
    pub env: &'static str,
    pub(crate) scope: Scope,
    pub kind: Kind,
    pub default: &'static str,
}

pub(crate) fn settings() -> impl Iterator<Item = &'static Setting> {
    let models = crate::providers::TOOLS
        .iter()
        .filter_map(|tool| tool.models.as_ref())
        .flat_map(|m| m.pair.iter().chain(m.extra));
    let remote = REMOTE.iter().filter(|_| cfg!(feature = "remote"));
    GENERAL.iter().chain(models).chain(OPERATIONS).chain(remote)
}

impl Setting {
    pub(crate) fn global(&self) -> bool {
        matches!(self.scope, Scope::Global | Scope::Shared)
    }
    pub(super) fn expand(&self, value: &str, home: &str) -> String {
        if matches!(self.kind, Kind::Path | Kind::Paths)
            && (value == "~" || value.starts_with("~/"))
        {
            return format!("{home}{}", &value[1..]);
        }
        value.into()
    }
    pub(super) fn fallback(&self, home: &str) -> String {
        if self.kind == Kind::Paths {
            return self
                .default
                .split(':')
                .map(|p| self.expand(p, home))
                .collect::<Vec<_>>()
                .join(":");
        }
        self.expand(self.default, home)
    }
}

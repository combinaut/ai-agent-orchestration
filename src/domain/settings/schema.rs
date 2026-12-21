use super::catalog::SETTINGS;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Global,
    Shared,
    Repo,
    Personal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Path,
    Effort,
    Reasoning,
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

pub(super) struct Setting {
    pub key: &'static str,
    pub env: &'static str,
    pub scope: Scope,
    pub kind: Kind,
    pub default: &'static str,
}

pub(super) fn settings() -> impl Iterator<Item = &'static Setting> {
    SETTINGS.iter()
}

impl Setting {
    pub(super) fn global(&self) -> bool {
        matches!(self.scope, Scope::Global | Scope::Shared)
    }
    pub(super) fn repo(&self) -> bool {
        self.scope != Scope::Global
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

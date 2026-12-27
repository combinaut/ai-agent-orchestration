use super::super::Sequence;
use super::{Repo, protected, selection::Selection};
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub(in crate::domain::guard) enum Branch {
    #[default]
    Original,
    Unknown,
    Named {
        name: String,
        cwd: PathBuf,
        created: bool,
        first: bool,
        features_only: bool,
        chained: bool,
    },
}

impl Branch {
    pub(in crate::domain::guard) fn mark_conditional(&mut self) {
        match self {
            Self::Named {
                features_only: true,
                chained,
                ..
            } => *chained = false,
            Self::Named { .. } => *self = Self::Unknown,
            Self::Original | Self::Unknown => {}
        }
    }
}

impl Repo<'_> {
    pub(super) fn switch(
        &self,
        args: &[&str],
        cwd: &Path,
        sequence: &mut Sequence<'_>,
        direct: bool,
    ) {
        if args.first() == Some(&"checkout") && args.windows(2).any(|pair| pair[0] == "--") {
            return;
        }
        let creating = args.iter().any(|arg| super::selection::create(arg));
        let words: Vec<_> = args
            .iter()
            .copied()
            .filter(|a| !matches!(*a, "-q" | "--quiet" | "--no-track" | "-f" | "--force"))
            .filter(|a| !creating || !matches!(*a, "-t" | "--track"))
            .collect();
        let branch = &sequence.branch;
        let mut next = match self.selection(&words, branch) {
            Selection::Unchanged => return,
            _ if sequence.piped => Branch::Unknown,
            Selection::Previous => self.previous(branch, cwd),
            Selection::Named { name, created } => Branch::Named {
                name: name.into(),
                cwd: cwd.into(),
                created,
                first: matches!(branch, Branch::Original),
                features_only: !protected(name) && self.features_only(branch),
                chained: true,
            },
            Selection::Unknown => Branch::Unknown,
        };
        if !direct {
            next.mark_conditional();
        }
        sequence.set_branch(self, next);
    }

    fn features_only(&self, branch: &Branch) -> bool {
        match branch {
            Branch::Original
            | Branch::Named {
                features_only: true,
                ..
            } => {
                let initial = self.branch();
                !initial.is_empty() && !protected(&initial)
            }
            Branch::Named { .. } | Branch::Unknown => false,
        }
    }

    fn previous(&self, previous: &Branch, cwd: &Path) -> Branch {
        let Branch::Named {
            first: true,
            chained: true,
            name,
            ..
        } = previous
        else {
            return Branch::Unknown;
        };
        let initial = self.branch();
        if initial.is_empty() || initial == *name || protected(&initial) {
            return Branch::Unknown;
        }
        Branch::Named {
            name: initial,
            cwd: cwd.into(),
            created: false,
            first: false,
            features_only: self.features_only(previous),
            chained: true,
        }
    }

    pub(super) fn select(&mut self, branch: &Branch, direct: bool) -> bool {
        let Branch::Named {
            name,
            created,
            features_only,
            chained,
            ..
        } = branch
        else {
            return matches!(branch, Branch::Unknown);
        };
        if !features_only && (!direct || !chained && protected(&self.branch())) {
            return true;
        }
        self.selected = Some(name.clone());
        self.created = *created;
        false
    }

    pub(super) fn branch(&self) -> String {
        self.selected
            .clone()
            .unwrap_or_else(|| self.read(&["symbolic-ref", "--quiet", "--short", "HEAD"]))
    }
    pub(super) fn default_remote(&self) -> String {
        let b = self.branch();
        [
            format!("branch.{b}.pushRemote"),
            "remote.pushDefault".into(),
            format!("branch.{b}.remote"),
        ]
        .iter()
        .map(|k| self.read(&["config", "--get", k]))
        .find(|v| !v.is_empty())
        .unwrap_or_else(|| "origin".into())
    }
    pub(super) fn implicit(&self, remote: &str) -> bool {
        let branch = self.branch();
        let upstream = if self.selected.is_some() {
            String::new()
        } else {
            self.read(&["rev-parse", "--abbrev-ref", "@{upstream}"])
        };
        let merge = self.read(&["config", "--get", &format!("branch.{branch}.merge")]);
        let configured = self.read(&["config", "--get-all", &format!("remote.{remote}.push")]);
        let mode = self.read(&["config", "--get", "push.default"]);
        protected(&branch)
            || protected(
                upstream
                    .split_once('/')
                    .map_or(upstream.as_str(), |(_, branch)| branch),
            )
            || protected(&merge)
            || configured.lines().any(protected)
            || configured.is_empty()
                && (mode == "matching"
                    || self.created
                        && matches!(mode.to_ascii_lowercase().as_str(), "upstream" | "tracking"))
    }
}

pub(super) fn changes_head(words: &[&str]) -> bool {
    match words {
        ["symbolic-ref", "HEAD", _, ..] => true,
        ["branch", flags @ ..] => flags.iter().any(|f| matches!(*f, "-m" | "-M" | "--move")),
        _ => false,
    }
}

use super::{Repo, protected, selection::Selection};

#[derive(Default)]
pub(in crate::domain::guard) enum Branch {
    #[default]
    Original,
    Unknown,
    Named {
        name: String,
        created: bool,
        first: bool,
        chained: bool,
    },
}

impl Repo<'_> {
    pub(super) fn switch(&self, args: &[&str], branch: &mut Branch, direct: bool) {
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
        *branch = match self.selection(&words, branch) {
            Selection::Files => return,
            _ if !direct => Branch::Unknown,
            Selection::Previous => self.previous(branch),
            Selection::Named { name, created } => Branch::Named {
                name: name.into(),
                created,
                first: matches!(branch, Branch::Original),
                chained: true,
            },
            Selection::Unknown => Branch::Unknown,
        };
    }

    fn previous(&self, previous: &Branch) -> Branch {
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
            created: false,
            first: false,
            chained: true,
        }
    }

    pub(super) fn select(&mut self, branch: &Branch, direct: bool) -> bool {
        let Branch::Named {
            name,
            created,
            chained,
            ..
        } = branch
        else {
            return matches!(branch, Branch::Unknown);
        };
        if !direct || (!chained && protected(&self.branch())) {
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

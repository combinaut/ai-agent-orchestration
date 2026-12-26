use super::{Repo, protected};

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
    pub(super) fn switch(&self, args: &[&str], previous: &Branch, direct: bool) -> Branch {
        if !direct {
            return Branch::Unknown;
        }
        let words: Vec<_> = args
            .iter()
            .copied()
            .filter(|a| !matches!(*a, "-q" | "--quiet"))
            .collect();
        let (name, created) = match words.as_slice() {
            ["switch" | "checkout", "-" | "@{-1}"] => return self.previous(previous),
            ["switch", "-c" | "--create", name]
            | ["switch", "-c" | "--create", name, _]
            | ["checkout", "-b", name]
            | ["checkout", "-b", name, _] => (*name, true),
            ["switch", name] => (*name, false),
            ["checkout", name] if self.local_branch(name) => (*name, false),
            _ => return Branch::Unknown,
        };
        if name.starts_with('-')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
        {
            return Branch::Unknown;
        }
        Branch::Named {
            name: name.into(),
            created,
            first: matches!(previous, Branch::Original),
            chained: true,
        }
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

    fn local_branch(&self, name: &str) -> bool {
        let reference = format!("refs/heads/{name}");
        !self
            .read(&["show-ref", "--verify", "--hash", &reference])
            .is_empty()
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

use super::{Repo, protected};
use crate::domain::guard::shell::Stage;

impl Repo<'_> {
    pub(super) fn selection(&self, stage: &Stage) -> Option<String> {
        let words = stage.words();
        let name = match words.as_slice() {
            ["git", "switch", name]
            | ["git", "switch", "-c", name]
            | ["git", "checkout", "-b", name] => *name,
            ["git", "checkout", name] if self.local_branch(name) => *name,
            _ => return None,
        };
        if name.starts_with('-')
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
        {
            return None;
        }
        Some(name.to_owned())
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
        protected(&branch)
            || protected(
                upstream
                    .split_once('/')
                    .map_or(upstream.as_str(), |(_, branch)| branch),
            )
            || protected(&merge)
            || configured.lines().any(protected)
            || configured.is_empty()
                && self.read(&["config", "--get", "push.default"]) == "matching"
    }
}

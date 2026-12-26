use super::{
    Denial, Scan,
    git::Repo,
    shell::{End, Stage},
};
use std::{collections::HashMap, path::Path};

impl Scan<'_> {
    pub(super) fn stages(
        &mut self,
        stages: &[Stage],
        cwd: &Path,
        raw: &str,
        depth: u8,
        strict: bool,
    ) -> Denial {
        let previous = self.branch.clone();
        for tree in self.branch.trees.values_mut() {
            tree.certain = None;
        }
        let result = self.sequence(stages, raw, depth, strict, cwd);
        self.branch = previous;
        result
    }
    fn sequence(
        &mut self,
        stages: &[Stage],
        raw: &str,
        depth: u8,
        strict: bool,
        cwd: &Path,
    ) -> Denial {
        let mut dirs = super::directories::Directories::new(cwd);
        let mut pipe = Vec::new();
        for stage in stages {
            if let Some(url) = &stage.download {
                self.download.get_or_insert_with(|| url.clone());
            }
            let words = stage.words();
            self.branch.direct = dirs.chain && stage.direct_git() && dirs.current.len() == 1;
            let parent = std::mem::replace(&mut self.job, stage.job);
            let verdict = dirs
                .current
                .iter()
                .find_map(|dir| self.stage(stage, dir, raw, &pipe, depth, strict));
            self.job = parent;
            if verdict.is_some() {
                return verdict;
            }
            dirs.advance(self.facts, stage);
            if stage.end == End::Pipe {
                pipe.push(words);
            } else {
                pipe.clear();
            }
        }
        stages
            .iter()
            .find_map(|stage| stage.input_error.map(str::to_owned))
    }
}

impl Stage {
    fn direct_git(&self) -> bool {
        self.name() == "git"
            && self.prefix.is_none()
            && self.wrapper.is_none()
            && self.assign.is_empty()
            && self.subs.is_empty()
    }
}

#[derive(Clone, Default)]
pub(super) struct Change {
    trees: HashMap<String, Selection>,
    direct: bool,
}

#[derive(Clone, Default)]
struct Selection {
    certain: Option<(String, bool)>,
    protected: bool,
}

impl Change {
    pub(super) fn record(&mut self, repo: &Repo<'_>, verb: &str, args: &[&str]) {
        let args = match args {
            ["-q" | "--quiet", rest @ ..] => rest,
            _ => args,
        };
        let (target, create) = match args {
            ["--", _, ..] | [_, "--", _, ..] if verb == "checkout" => return,
            ["-b" | "-B" | "-c" | "-C", name, ..] => (*name, true),
            [name] => (*name, false),
            _ => ("", false),
        };
        let tree = self.trees.entry(repo.tree()).or_default();
        tree.certain = None;
        if target.is_empty()
            || target.starts_with('-')
            || target.contains(['$', '`', '*', '?', '['])
        {
            tree.protected |= args.contains(&"-")
                || args
                    .iter()
                    .any(|a| super::git::protected(a) || a.contains(['$', '`']));
            return;
        }
        tree.protected |= super::git::protected(target) || repo.tracks_protected(target);
        if self.direct && repo.identity.is_empty() && (create || repo.local(target)) {
            let upstream = create
                && args.get(2).is_some_and(|start| {
                    start
                        .split_once('/')
                        .is_some_and(|(_, name)| super::git::protected(name))
                });
            tree.certain = Some((target.into(), upstream));
            tree.protected |= upstream;
        }
    }

    pub(super) fn branch(&self, repo: &Repo<'_>, implicit: bool) -> (String, bool, bool) {
        if self.trees.is_empty() {
            return (repo.branch(), false, false);
        }
        let Some(tree) = self.trees.get(&repo.tree()) else {
            return (repo.branch(), false, false);
        };
        if self.direct
            && repo.identity.is_empty()
            && let Some((target, upstream)) = &tree.certain
        {
            return (target.clone(), implicit && *upstream, true);
        }
        (repo.branch(), tree.protected, false)
    }
}

impl Repo<'_> {
    fn tree(&self) -> String {
        self.read(&["rev-parse", "--absolute-git-dir"])
    }

    fn local(&self, target: &str) -> bool {
        self.read(&[
            "show-ref",
            "--verify",
            "--hash",
            &format!("refs/heads/{target}"),
        ])
        .len()
            >= 40
    }

    fn tracks_protected(&self, target: &str) -> bool {
        super::git::protected(&self.read(&["config", "--get", &format!("branch.{target}.merge")]))
    }
}

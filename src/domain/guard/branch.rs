use super::{
    Denial, Scan,
    git::Repo,
    shell::{End, Stage},
};
use std::path::{Path, PathBuf};

impl Scan<'_> {
    pub(super) fn stages(
        &mut self,
        stages: &[Stage],
        cwd: &Path,
        raw: &str,
        depth: u8,
        strict: bool,
    ) -> Denial {
        let previous = std::mem::take(&mut self.branch);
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
            let parent = std::mem::replace(&mut self.job, stage.job);
            let verdict = dirs
                .current
                .iter()
                .find_map(|dir| self.stage(stage, dir, raw, &pipe, depth, strict));
            self.job = parent;
            if verdict.is_some() {
                return verdict;
            }
            self.branch.advance(stage, &dirs.current);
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

fn is_switch(mut args: &[&str]) -> bool {
    while let Some((flag, rest)) = args.split_first() {
        if !flag.starts_with('-') {
            return matches!(*flag, "checkout" | "switch");
        }
        args = if matches!(*flag, "-C" | "-c" | "--git-dir" | "--work-tree") {
            rest.get(1..).unwrap_or_default()
        } else {
            rest
        };
    }
    false
}

#[derive(Default)]
pub(super) struct Change {
    target: Option<String>,
    certain: Option<PathBuf>,
    uncertain: bool,
    started: bool,
}

impl Change {
    pub(super) fn advance(&mut self, stage: &Stage, dirs: &[PathBuf]) {
        self.certain = None;
        let first = !self.started;
        self.started = true;
        let words = stage.words();
        if stage.name() != "git" || !is_switch(&words[1..]) {
            return;
        }
        let [_, _, target] = words.as_slice() else {
            self.uncertain = true;
            return;
        };
        if target.starts_with('-') || target.contains(['$', '`', '*', '?', '[']) {
            self.uncertain = true;
            return;
        }
        self.uncertain |= self.target.as_deref().is_some_and(super::git::protected);
        self.target = Some((*target).into());
        if first
            && stage.end == End::And
            && stage.wrapper.is_none()
            && stage.assign.is_empty()
            && stage.subs.is_empty()
            && let [dir] = dirs
        {
            self.certain = Some(dir.clone());
        }
    }

    pub(super) fn branch(&self, repo: &Repo<'_>) -> (String, bool, bool) {
        let Some(target) = &self.target else {
            return (repo.branch(), self.uncertain, false);
        };
        if self.certain.as_deref() == Some(repo.cwd.as_path())
            && repo.identity.is_empty()
            && repo
                .read(&[
                    "show-ref",
                    "--verify",
                    "--hash",
                    &format!("refs/heads/{target}"),
                ])
                .len()
                >= 40
        {
            return (target.clone(), self.uncertain, true);
        }
        (
            repo.branch(),
            self.uncertain
                || super::git::protected(target)
                || super::git::protected(&repo.read(&[
                    "config",
                    "--get",
                    &format!("branch.{target}.merge"),
                ])),
            false,
        )
    }
}

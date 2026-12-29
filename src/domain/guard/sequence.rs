use super::{
    Denial, Facts, Scan, Stage, directories,
    git::{Branch, Repo},
    path,
    shell::End,
};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Sequence<'a> {
    pub(super) pipe: Vec<Vec<&'a str>>,
    pub(super) branch: Branch,
    pub(super) piped: bool,
    pub(super) unknown_cwd: bool,
    subshells: Vec<(Vec<PathBuf>, Branch)>,
}

impl Scan<'_> {
    pub(super) fn stages(
        &mut self,
        stages: &[Stage],
        cwd: &Path,
        raw: &str,
        depth: u8,
        strict: bool,
    ) -> Denial {
        let mut dirs = directories::Directories::new(cwd);
        let mut sequence = Sequence::default();
        let mut previous = End::List;
        for stage in stages {
            sequence.piped = pipe(previous) || pipe(stage.end);
            sequence.unknown_cwd = dirs.unknown;
            if let Some(url) = &stage.download {
                self.download.get_or_insert_with(|| url.clone());
            }
            let words = stage.words();
            let parent = std::mem::replace(&mut self.job, stage.job);
            let verdict = dirs
                .current
                .iter()
                .find_map(|dir| self.stage(stage, dir, raw, &mut sequence, depth, strict));
            self.job = parent;
            if verdict.is_some() {
                return verdict;
            }
            sequence.advance(self.facts, previous, stage, &dirs.current);
            previous = stage.end;
            dirs.advance(self.facts, stage);
            if stage.end == End::Pipe {
                sequence.pipe.push(words);
            } else {
                sequence.pipe.clear();
            }
        }
        stages
            .iter()
            .find_map(|stage| stage.input_error.map(str::to_owned))
    }
}

fn pipe(end: End) -> bool {
    matches!(end, End::Pipe | End::PipeBoth)
}

impl Sequence<'_> {
    pub(super) fn set_branch(&mut self, repo: &Repo<'_>, branch: Branch) {
        for (dirs, saved) in &mut self.subshells {
            if dirs.iter().any(|dir| repo.same_tree(dir)) {
                saved.clone_from(&branch);
                saved.mark_conditional();
            }
        }
        self.branch = branch;
    }

    fn advance(&mut self, facts: &dyn Facts, previous: End, stage: &Stage, dirs: &[PathBuf]) {
        if matches!(stage.name(), "pushd" | "popd") {
            self.branch = Branch::Unknown;
        } else if (previous == End::Or || stage.end == End::Or)
            && matches!(self.branch, Branch::Named { chained: true, .. })
        {
            self.branch.mark_conditional();
        }
        if matches!(stage.name(), "eval" | "source" | ".")
            || super::scripts::is_shell(stage.name()) && stage.script().is_none()
        {
            self.branch.forget_selection();
            for (_, saved) in &mut self.subshells {
                saved.forget_selection();
            }
        }
        self.branch.advance(facts, previous, stage);
        match stage.end {
            End::Open => self.subshells.push((dirs.to_vec(), self.branch.clone())),
            End::Close => {
                if let Some((_, branch)) = self.subshells.pop() {
                    self.branch = branch;
                }
            }
            _ => {}
        }
    }
}

impl Branch {
    fn forget_selection(&mut self) {
        if matches!(self, Self::Named { .. }) {
            *self = Self::Unknown;
        }
    }

    fn advance(&mut self, facts: &dyn Facts, previous: End, stage: &Stage) {
        let Self::Named { chained, cwd, .. } = self else {
            return;
        };
        if stage.name() == "cd" {
            let Some(next) = stage
                .args
                .last()
                .filter(|_| stage.args.len() > 1)
                .and_then(|name| facts.directory(&path(facts, cwd, name)))
                .filter(|next| Repo::new(facts, cwd).same_tree(next))
            else {
                *self = Self::Unknown;
                return;
            };
            *cwd = next;
        }
        if !stage.args.is_empty() || previous == End::Close {
            *chained &= stage.end == End::And || pipe(stage.end);
        }
    }
}

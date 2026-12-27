use super::{
    Denial, Scan, Stage, directories,
    git::Branch,
    shell::{self, End},
};
use std::path::Path;

#[derive(Default)]
pub(super) struct Sequence<'a> {
    pub(super) pipe: Vec<Vec<&'a str>>,
    pub(super) branch: Branch,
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
        for (index, stage) in stages.iter().enumerate() {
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
            sequence.branch.advance(&stages[..index], stage);
            let before_close = (stage.end == shell::End::Close).then(|| dirs.current.clone());
            dirs.advance(self.facts, stage);
            if before_close.is_some_and(|before| before != dirs.current) {
                sequence.branch = Branch::Original;
            }
            if stage.end == shell::End::Pipe {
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

impl Branch {
    fn advance(&mut self, before: &[Stage], stage: &Stage) {
        if matches!(stage.name(), "pushd" | "popd") {
            *self = Self::Unknown;
        }
        let Self::Named { chained, .. } = self else {
            return;
        };
        if before
            .last()
            .is_some_and(|s| matches!(s.end, End::Or | End::Pipe | End::PipeBoth))
            || matches!(stage.name(), "cd" | "eval" | "source" | ".")
            || super::scripts::is_shell(stage.name())
        {
            *self = Self::Unknown;
        } else if !stage.args.is_empty() {
            *chained &= stage.end == End::And;
        }
    }
}

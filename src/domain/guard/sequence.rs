use super::{Denial, Scan, Stage, directories, shell};
use std::path::Path;

#[derive(Default)]
pub(super) struct Sequence<'a> {
    pub(super) pipe: Vec<Vec<&'a str>>,
    pub(super) switched: bool,
    pub(super) selection: Option<&'a Stage>,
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
            sequence.selection = preceding_switch(&stages[..index], stage);
            if let Some(url) = &stage.download {
                self.download.get_or_insert_with(|| url.clone());
            }
            let words = stage.words();
            if matches!(stage.name(), "cd" | "pushd" | "popd") {
                sequence.switched = false;
            }
            let parent = std::mem::replace(&mut self.job, stage.job);
            let verdict = dirs
                .current
                .iter()
                .find_map(|dir| self.stage(stage, dir, raw, &mut sequence, depth, strict));
            self.job = parent;
            if verdict.is_some() {
                return verdict;
            }
            let before_close = (stage.end == shell::End::Close).then(|| dirs.current.clone());
            dirs.advance(self.facts, stage);
            if before_close.is_some_and(|before| before != dirs.current) {
                sequence.switched = false;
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

fn preceding_switch<'a>(before: &'a [Stage], push: &Stage) -> Option<&'a Stage> {
    use super::{git::Action, shell::End};
    if push.direct_git != Some(Action::Push) {
        return None;
    }
    let (switch, earlier) = before.split_last()?;
    if switch.direct_git != Some(Action::Switch) || switch.end != End::And {
        return None;
    }
    if earlier
        .last()
        .is_some_and(|s| matches!(s.end, End::Or | End::Pipe | End::PipeBoth))
    {
        return None;
    }
    Some(switch)
}

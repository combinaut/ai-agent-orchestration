use super::{
    Facts, path,
    shell::{End, Stage},
};
use std::path::{Path, PathBuf};
pub(super) struct Directories {
    pub current: Vec<PathBuf>,
    pub unknown: bool,
    stack: Vec<(Vec<PathBuf>, bool)>,
    conditional: Option<bool>,
    skip: bool,
}
impl Directories {
    pub(super) fn new(cwd: &Path) -> Self {
        Self {
            current: vec![cwd.into()],
            unknown: false,
            stack: vec![],
            conditional: None,
            skip: false,
        }
    }
    pub(super) fn advance(&mut self, f: &dyn Facts, s: &Stage) {
        let words = s.words();
        if let ["cd", args @ ..] = words.as_slice()
            && !self.skip
        {
            self.change(f, args);
        }
        match s.end {
            End::Open => self.stack.push((self.current.clone(), self.unknown)),
            End::Close => {
                if let Some(saved) = self.stack.pop() {
                    (self.current, self.unknown) = saved;
                }
            }
            End::And => {}
            _ => self.unknown = false,
        }
        self.skip = matches!((s.end, s.name()), (End::And, "false") | (End::Or, "true"));
        self.conditional =
            matches!(s.end, End::And | End::Or).then_some(!matches!(s.name(), "true" | "false"));
    }
    fn change(&mut self, f: &dyn Facts, args: &[&str]) {
        let Some(name) = args.last() else { return };
        let mut next: Vec<_> = self
            .current
            .iter()
            .filter_map(|d| f.directory(&path(f, d, name)))
            .collect();
        self.unknown =
            next.is_empty() && !matches!(name.trim_end_matches('/'), "$HOME" | "${HOME}");
        if next.is_empty() {
            return;
        }
        if self.conditional == Some(true) {
            next.append(&mut self.current);
        }
        next.sort();
        next.dedup();
        self.current = next;
    }
}

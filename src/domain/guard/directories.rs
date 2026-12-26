use super::{
    Facts, path,
    shell::{End, Stage},
};
use std::path::{Path, PathBuf};
pub(super) struct Directories {
    pub current: Vec<PathBuf>,
    stack: Vec<Vec<PathBuf>>,
    conditional: Option<bool>,
    skip: bool,
    pub(super) chain: bool,
}
impl Directories {
    pub(super) fn new(cwd: &Path) -> Self {
        Self {
            current: vec![cwd.into()],
            stack: vec![],
            conditional: None,
            skip: false,
            chain: true,
        }
    }
    pub(super) fn advance(&mut self, f: &dyn Facts, s: &Stage) {
        let words = s.words();
        if let ["cd", args @ ..] = words.as_slice()
            && !self.skip
        {
            self.change(f, args, self.chain && s.end == End::And);
        }
        match s.end {
            End::Open => self.stack.push(self.current.clone()),
            End::Close => self.current = self.stack.pop().unwrap_or_else(|| self.current.clone()),
            _ => {}
        }
        self.chain &= s.end == End::And;
        self.skip = matches!((s.end, s.name()), (End::And, "false") | (End::Or, "true"));
        self.conditional =
            matches!(s.end, End::And | End::Or).then_some(!matches!(s.name(), "true" | "false"));
    }
    fn change(&mut self, f: &dyn Facts, args: &[&str], certain: bool) {
        let Some(name) = args.last() else { return };
        let mut next: Vec<_> = self
            .current
            .iter()
            .filter_map(|d| f.directory(&path(f, d, name)))
            .collect();
        if next.is_empty() {
            return;
        }
        if !certain && self.conditional == Some(true) {
            next.append(&mut self.current);
        }
        next.sort();
        next.dedup();
        self.current = next;
    }
}

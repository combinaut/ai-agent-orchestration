use super::{Error, Facts, Path, PathBuf, Record};
use crate::domain::setup::HerdrHook;
use std::collections::BTreeSet;

impl Record {
    pub(super) fn owned_hooks(&self, hook: HerdrHook) -> &BTreeSet<PathBuf> {
        match hook {
            HerdrHook::Claude => &self.herdr_claude,
            HerdrHook::Codex => &self.herdr_codex,
        }
    }

    fn owned_hooks_mut(&mut self, hook: HerdrHook) -> &mut BTreeSet<PathBuf> {
        match hook {
            HerdrHook::Claude => &mut self.herdr_claude,
            HerdrHook::Codex => &mut self.herdr_codex,
        }
    }

    pub(in crate::external::setup) fn claim(
        &mut self,
        facts: &Facts,
        hook: HerdrHook,
        dir: &Path,
        own: bool,
    ) -> Result<(), Error> {
        if !own || !self.owned_hooks_mut(hook).insert(dir.to_owned()) {
            return Ok(());
        }
        let result = self.save(facts);
        if result.is_err() {
            self.owned_hooks_mut(hook).remove(dir);
        }
        result
    }
}

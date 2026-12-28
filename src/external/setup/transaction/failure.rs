use super::{Error, Facts, Path, Transaction, relocate};

impl Transaction {
    pub(in crate::external::setup) fn restore_legacy(
        self,
        facts: &Facts,
        backup: &Path,
        error: &Error,
    ) -> Error {
        match self.rollback(facts, backup) {
            Ok(None) => Error::Probe(format!("{error}. Restored the old kit.")),
            Ok(Some(note)) => Error::Probe(format!("{error}. {note}")),
            Err(failure) => Error::Probe(format!("{error}. {failure}")),
        }
    }

    pub(in crate::external::setup) fn failure(
        &self,
        facts: &Facts,
        backup: &Path,
        error: Error,
        resumed: Result<(), Error>,
    ) -> Error {
        let mut details = vec![];
        if let Err(e) = resumed {
            details.push(e.to_string());
        }
        if let Err(e) = relocate::recover(facts) {
            details.push(format!("Watcher recovery: {e}"));
        }
        if matches!(error, Error::Services(_)) && details.is_empty() {
            return error;
        }
        let state = if super::super::relocating(facts)
            && facts.layout.orch.join("setup/journal/complete").exists()
        {
            "Data migration is complete."
        } else {
            "Completed changes remain in place."
        };
        if let Some(last) = &self.last {
            details.push(format!("Last completed action: {last}."));
        }
        if facts.switching && facts.units.services.values().any(|active| *active) {
            details.push("Check watchers with orch doctor.".into());
        }
        details.push("Run orch setup again to continue.".into());
        if backup.is_dir() {
            details.push(format!("Backup location: {}", backup.display()));
        }
        Error::Probe(format!("{error} {state} {}", details.join(" ")))
    }
}

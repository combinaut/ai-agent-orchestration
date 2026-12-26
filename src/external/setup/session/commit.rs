use super::super::relocate;
use super::{Action, Error, Event, Facts, Session, Source, Transaction};

impl Session {
    pub(super) fn run_install(
        &self,
        facts: &Facts,
        source: &Source,
        config: &str,
        progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
        bridge: bool,
    ) -> Result<(), Error> {
        let mut tx = Transaction::begin(facts, &self.backup)?;
        let installed = relocate::pause(facts)
            .and_then(|()| self.install(facts, source, config, progress, &mut tx));
        let resumed = relocate::resume(facts);
        if bridge {
            let result = installed.and(resumed).and_then(|()| self.finish());
            return result.map_err(|error| tx.restore_legacy(facts, &self.backup, &error));
        }
        if matches!(&installed,Err(Error::Io(err)) if err.kind()==std::io::ErrorKind::Interrupted || err.raw_os_error()==Some(5))
        {
            if let Some(notice) = tx.rollback(facts, &self.backup)? {
                return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, notice).into());
            }
        } else if let Err(error) = installed {
            return Err(tx.failure(facts, &self.backup, error, resumed));
        }
        installed.and(resumed)
    }
}

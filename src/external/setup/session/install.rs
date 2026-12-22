use super::{Action, Error, Facts, Session, Source, apply, fs, git};
use std::path::PathBuf;

pub(crate) enum Event<'a> {
    Start,
    Notice(&'a str),
    Backup(&'a std::path::Path, &'a std::path::Path),
    Done,
    Failed(&'a str),
    Skipped,
}

#[derive(Default)]
struct Failures {
    errors: Vec<String>,
    stopped: Vec<PathBuf>,
}

impl Failures {
    fn skip(&self, action: &Action) -> bool {
        match action {
            Action::Remove(path) => self.stopped.contains(path),
            Action::Register(_) | Action::Restart(_) => !self.stopped.is_empty(),
            Action::Write(path) => {
                self.stopped.iter().any(|p| p.parent() == path.parent())
                    || !self.errors.is_empty() && path.ends_with(".registered-revision")
            }
            _ => false,
        }
    }
    fn record(&mut self, action: &Action, error: &Error) -> Result<Event<'_>, Error> {
        let label = action
            .to_string()
            .replacen('\t', " ", 1)
            .replace('\t', " -> ");
        let mut text = format!("{label}: {error}");
        match action {
            Action::Remove(p)
                if !p.file_name().is_some_and(|s| {
                    let name = s.to_string_lossy();
                    name.starts_with("orch.coord-") || name.starts_with("com.combinaut.coord-")
                }) =>
            {
                return Err(Error::Probe(text));
            }
            Action::Stop(p) | Action::Remove(p) => {
                text.push_str(" (not removed)");
                self.stopped.push(p.clone());
            }
            Action::Register(_) => text.push_str(" (not registered)"),
            Action::Restart(_) => text.push_str(" (not restarted)"),
            _ => return Err(Error::Probe(text)),
        }
        self.errors.push(text);
        Ok(Event::Failed(&self.errors[self.errors.len() - 1]))
    }
}

fn completion(writer: &apply::Writer<'_>, action: &Action) -> Event<'static> {
    if writer.notice.is_some() && matches!(action, Action::StartSidebar | Action::RetireRadar) {
        Event::Skipped
    } else {
        Event::Done
    }
}

fn report_changes(
    writer: &mut apply::Writer<'_>,
    index: usize,
    action: &Action,
    progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
) -> Result<(), Error> {
    if let Some(note) = writer.notice.take() {
        progress(index, action, Event::Notice(&note))?;
    }
    for (path, dest) in writer.saved.drain(..) {
        progress(index, action, Event::Backup(&path, &dest))?;
    }
    Ok(())
}

impl Session {
    pub(super) fn install(
        &self,
        facts: &Facts,
        source: &Source,
        config: &str,
        progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let actions = super::plan(facts);
        let mut writer = apply::Writer::new(facts, &actions, config)?;
        let mut failures = Failures::default();
        for (index, action) in actions.iter().enumerate() {
            progress(index, action, Event::Start)?;
            let event = if failures.skip(action) {
                Event::Skipped
            } else if let Err(e) = self.execute(source, &mut writer, action) {
                failures.record(action, &e)?
            } else {
                completion(&writer, action)
            };
            report_changes(&mut writer, index, action, progress)?;
            progress(index, action, event)?;
        }
        if let Some(first) = actions.first() {
            for note in &facts.settings.notices {
                progress(0, first, Event::Notice(note))?;
            }
        }
        if !facts.links_only {
            for note in self.config_notices(config) {
                progress(
                    actions.len(),
                    &Action::Write(facts.settings.path.clone()),
                    Event::Notice(&note),
                )?;
            }
        }
        if failures.errors.is_empty() {
            return Ok(());
        }
        Err(Error::Services(failures.errors.join("\n")))
    }
    fn execute(
        &self,
        source: &Source,
        writer: &mut apply::Writer<'_>,
        action: &Action,
    ) -> Result<(), Error> {
        match action {
            Action::Clone(path) => {
                fs::create_dir_all(apply::parent(path)?)?;
                fs::rename(&source.root, path)?;
            }
            Action::Update(path) => {
                git(path, &["merge", "-q", "--ff-only", self.revision.trim()])?;
            }
            _ => writer.execute(action)?,
        }
        Ok(())
    }
}

#[test]
fn failed_link_reports_source_and_destination() {
    let mut failures = Failures::default();
    let action = Action::Link("/dest".into(), "/src".into());
    let result = failures.record(&action, &Error::Probe("denied".into()));
    assert!(matches!(result,Err(Error::Probe(s)) if s=="link /dest -> /src: denied"));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_retirement_blocks_removal_and_new_jobs() {
        let mut failures = Failures::default();
        let old = PathBuf::from("com.combinaut.coord-watcher-hog.plist");
        let new = PathBuf::from("orch.coord-watcher-hog.plist");
        let event = failures
            .record(&Action::Stop(old.clone()), &Error::Probe("stuck".into()))
            .unwrap();
        assert!(matches!(event,Event::Failed(s) if s.contains("not removed")));
        assert!(failures.skip(&Action::Write(old.clone())));
        assert!(failures.skip(&Action::Remove(old)));
        assert!(failures.skip(&Action::Register(new.clone())));
        assert!(failures.skip(&Action::Restart(new)));
        let revision = PathBuf::from(".registered-revision");
        assert!(failures.skip(&Action::Write(revision.clone())));
        assert!(!failures.skip(&Action::Remove(revision)));
    }

    #[test]
    fn failed_registration_and_restart_preserve_revision() {
        for action in [
            Action::Register("unit".into()),
            Action::Restart("unit".into()),
        ] {
            let mut failures = Failures::default();
            assert!(matches!(
                failures.record(&action, &Error::Probe("failed".into())),
                Ok(Event::Failed(_))
            ));
            assert!(failures.skip(&Action::Write(".registered-revision".into())));
            assert!(!failures.skip(&Action::Register("other".into())));
        }
    }
}

mod notices;

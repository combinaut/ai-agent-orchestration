use super::{Action, Error, Facts, Session, Source, apply, fs};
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
    if writer.notice.is_some()
        && matches!(
            action,
            Action::StartSidebar | Action::RetireRadar | Action::InstallHerdrHook(_)
        )
    {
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
        tx: &mut super::Transaction,
    ) -> Result<(), Error> {
        let actions = super::plan(facts);
        if tx.skipped_endpoints
            && let Some(first) = actions.first()
        {
            progress(
                0,
                first,
                Event::Notice("Backup skipped named pipes and sockets."),
            )?;
        }
        let mut writer = apply::Writer::new(facts, &actions, config)?;
        writer.backup.clone_from(&self.backup);
        writer.original = self.original.as_deref();
        writer.record = Some(std::mem::take(&mut tx.record));
        let mut failures = Failures::default();
        for (index, action) in actions.iter().enumerate() {
            progress(index, action, Event::Start)?;
            tx.before(facts, action)?;
            let event = if failures.skip(action) {
                Event::Skipped
            } else if let Err(e) = self.execute(source, &mut writer, action, tx) {
                failures.record(action, &e)?
            } else {
                tx.applied(action, &source.root, &mut writer)?;
                completion(&writer, action)
            };
            report_changes(&mut writer, index, action, progress)?;
            progress(index, action, event)?;
        }
        self.notices(facts, config, &actions, writer.record.as_ref(), progress)?;
        if failures.errors.is_empty() {
            return Ok(());
        }
        Err(Error::Services(failures.errors.join("\n")))
    }
    fn notices(
        &self,
        facts: &Facts,
        config: &str,
        actions: &[Action],
        record: Option<&super::super::uninstall::Record>,
        progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        if let Some(first) = actions.first() {
            for note in &self.facts.settings.notices {
                progress(0, first, Event::Notice(note))?;
            }
        }
        if facts.units.herdr_missing {
            progress(
                actions.len(),
                &Action::Write(facts.settings.path.clone()),
                Event::Notice("Watcher services skipped because Herdr is unavailable."),
            )?;
        }
        if !facts.links_only {
            for note in self.config_notices(config, record) {
                progress(
                    actions.len(),
                    &Action::Write(facts.settings.path.clone()),
                    Event::Notice(&note),
                )?;
            }
        }
        Ok(())
    }
    fn execute(
        &self,
        source: &Source,
        writer: &mut apply::Writer<'_>,
        action: &Action,
        tx: &mut super::Transaction,
    ) -> Result<(), Error> {
        if let Some(record) = &mut writer.record {
            record.track(&self.facts, action)?;
        }
        match action {
            Action::InstallHerdrHook(hook) => {
                if let Err(error) = tx.install_herdr_hook(writer.facts, &mut writer.record, *hook) {
                    writer.notice = Some(format!("{} failed: {error}", hook.label()));
                }
            }
            Action::Clone(path) => {
                fs::create_dir_all(apply::parent(path)?)?;
                fs::rename(&source.root, path)?;
            }
            Action::Update(path) => tx.update(path, self.revision.trim())?,
            _ => writer.execute(action)?,
        }
        if let Action::Remove(path) = action
            && let Some(record) = &mut writer.record
        {
            record.removed(&self.facts, path)?;
        }
        Ok(())
    }
}

mod notices;
#[cfg(test)]
mod tests;

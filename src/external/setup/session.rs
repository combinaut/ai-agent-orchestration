use super::{
    Error, Facts, Path, Source, apply, child, fs, git, inspect_locked, layout, machine, read,
    required_home, settings,
};
use crate::domain::setup::{Action, config::prepare, plan};
mod install;
mod lock;
use super::transaction::Transaction;
pub(crate) use install::Event;
pub(super) use lock::Lock;

pub(crate) struct Session {
    pub facts: Facts,
    pub config: String,
    original: Option<String>,
    legacy: Option<String>,
    checkout: Option<tempfile::TempDir>,
    revision: String,
    pub backup: std::path::PathBuf,
}
mod stage;
use stage::stage;
fn check_plan(facts: &Facts) -> Result<(), Error> {
    for action in plan(facts) {
        if let Action::Refuse(reason) = action {
            return Err(Error::Refused(reason));
        }
    }
    Ok(())
}
impl Session {
    pub(crate) fn open(links: bool, adapter: Option<String>) -> Result<Self, Error> {
        let home = required_home()?;
        let layout = layout(home.clone(), &settings(&home, adapter.clone(), links)?)?;
        super::relocate::validate(&layout)?;
        if let Some(pid) = super::relocate::owner(&layout, false)? {
            return Err(Error::Refused(Facts::locked(pid)));
        }
        if links && (!layout.manifest().is_file() || !super::relocate::complete(&layout.orch)?) {
            return Err(Error::Refused(
                "--links-only needs an existing install. Run orch setup first.".into(),
            ));
        }
        if which::which("git").is_err() {
            return Err(Error::Refused(
                "git not found. Install git, then run this again".into(),
            ));
        }
        machine::preflight()?;
        Self::load(&layout, links, adapter)
    }
    fn load(layout: &super::Layout, links: bool, adapter: Option<String>) -> Result<Self, Error> {
        let checkout = stage(&layout.repo)?;
        let root = stage::root(checkout.as_ref());
        let mut facts = inspect_locked(root.clone(), links, adapter, false, true)?;
        check_plan(&facts)?;
        if lock::pending(layout)? {
            facts
                .settings
                .notices
                .push("Setup was interrupted. Finishing the installation.".into());
        }
        let source = Source::select(root, layout, &facts.checkout)?;
        let revision = git(&source.root, &["rev-parse", source.revision])?;
        let original = super::relocate::original(&facts)?;
        let legacy = facts.settings.migration.as_deref().map(read).transpose()?;
        let config = if links {
            String::new()
        } else {
            let text = match &original {
                Some(s) => settings::migrated(layout, s)?,
                None => source.text(Path::new("config/orchestration.toml.example"))?,
            };
            prepare(&facts.settings, &text, legacy.as_deref())?
        };
        configure(&mut facts, &config, original.as_deref())?;
        Ok(Self {
            backup: super::backup_path(&facts.layout),
            facts,
            config,
            original,
            legacy,
            checkout,
            revision,
        })
    }
    pub(crate) fn preview(&mut self, text: &str) -> Result<Vec<Action>, Error> {
        configure(&mut self.facts, text, self.original.as_deref())?;
        Ok(plan(&self.facts))
    }
    pub(crate) fn apply(
        &self,
        config: &str,
        mut progress: impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let _locks = self.apply_changes(config, &mut progress)?;
        if self.facts.links_only {
            return Ok(());
        }
        self.verify_guards()
    }
    fn apply_changes(
        &self,
        config: &str,
        progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
    ) -> Result<Option<(Lock, Lock)>, Error> {
        if plan(&self.facts).is_empty()
            && !lock::pending(&self.facts.layout)?
            && super::uninstall::record_current(&self.facts)?
        {
            let (facts, source) = self.recheck(config)?;
            let mut tx = Transaction::default();
            self.install(&facts, &source, config, progress, &mut tx)?;
            return Ok(None);
        }
        check_plan(&self.facts)?;
        let layout = &self.facts.layout;
        let absent = [
            layout.orch.join("setup"),
            layout.orch.clone(),
            layout.claude(),
        ]
        .into_iter()
        .filter(|p| !p.exists())
        .collect::<Vec<_>>();
        let lock = Lock::acquire(layout.claude().join(".orch-install.lock"))?;
        super::relocate::validate(layout)?;
        let new = Lock::acquire(layout.orch.join("setup/install.lock"))?;
        let (facts, source) = self.recheck(config)?;
        let result = self.run_install(&facts, &source, config, progress);
        if let Err(e) = result {
            drop((lock, new));
            for dir in absent {
                let _ = fs::remove_dir(dir);
            }
            return Err(e);
        }
        Ok(Some((lock, new)))
    }
    fn run_install(
        &self,
        facts: &Facts,
        source: &Source,
        config: &str,
        progress: &mut impl FnMut(usize, &Action, Event<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut tx = Transaction::begin(facts, &self.backup)?;
        let installed = super::relocate::pause(facts)
            .and_then(|()| self.install(facts, source, config, progress, &mut tx));
        let resumed = super::relocate::resume(facts);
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
    fn recheck(&self, config: &str) -> Result<(Facts, Source), Error> {
        let layout = &self.facts.layout;
        let root = stage::root(self.checkout.as_ref());
        let adapter = if self.facts.settings.herdr {
            "herdr"
        } else {
            "none"
        };
        let mut facts = inspect_locked(
            root.clone(),
            self.facts.links_only,
            Some(adapter.into()),
            true,
            true,
        )?;
        let source = Source::select(root, layout, &facts.checkout)?;
        let current = super::relocate::original(&facts)?;
        configure(&mut facts, config, current.as_deref())?;
        if current != self.original
            || facts.units.legacy_jobs != self.facts.units.legacy_jobs
            || facts.settings.conversions != self.facts.settings.conversions
            || facts.settings.migration.as_deref().map(read).transpose()? != self.legacy
            || facts.layout.repo != layout.repo
            || facts.settings.snippets != self.facts.settings.snippets
            || facts.settings.legacy_values != self.facts.settings.legacy_values
            || plan(&facts) != plan(&self.facts)
            || git(&source.root, &["rev-parse", source.revision])? != self.revision
        {
            return Err(Error::Refused(
                "installation changed; review setup again".into(),
            ));
        }
        Ok((facts, source))
    }
}
mod configure;
use configure::configure;
mod repair;
pub(crate) use repair::repair;

#[cfg(test)]
mod idempotence;

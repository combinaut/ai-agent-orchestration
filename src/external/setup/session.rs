use super::{
    Error, Facts, Path, PathBuf, Source, apply, child, fs, git, inspect_locked, layout, machine,
    read, settings, variable,
};
use crate::domain::setup::{Action, config::prepare, plan};
mod install;
mod lock;
pub(crate) use install::Event;
use lock::Lock;
use std::os::unix::fs::MetadataExt;
pub(crate) struct Session {
    pub facts: Facts,
    pub config: String,
    original: Option<String>,
    legacy: Option<String>,
    checkout: Option<tempfile::TempDir>,
    revision: String,
}
fn stage(repo: &Path) -> Result<Option<tempfile::TempDir>, Error> {
    let url = super::checkout::url();
    if repo.join(".git").exists() {
        super::checkout::validate_origin(repo, &url)?;
        git(repo, &["fetch", "-q", "origin"])?;
        return Ok(None);
    }
    if repo.try_exists()? {
        return Err(Error::Refused(format!(
            "{} is not a git clone",
            repo.display()
        )));
    }
    let root = repo
        .ancestors()
        .find(|p| p.is_dir())
        .ok_or_else(|| Error::Refused("missing parent".into()))?;
    let temp = std::env::temp_dir();
    let device = root.metadata()?.dev();
    let stage = if temp.metadata().is_ok_and(|m| m.dev() == device) {
        temp.as_path()
    } else {
        root
    };
    let dir = tempfile::Builder::new()
        .prefix("orch-setup-")
        .tempdir_in(stage)?;
    let result = child::run("git", |c| {
        c.args(["clone", "-q", "--", &url]).arg(dir.path())
    })?;
    apply::check("git clone", &result)?;
    Ok(Some(dir))
}
fn check_plan(facts: &Facts) -> Result<(), Error> {
    if let [Action::Refuse(reason)] = plan(facts).as_slice() {
        return Err(Error::Refused(reason.clone()));
    }
    Ok(())
}
impl Session {
    pub(crate) fn open(links: bool, adapter: Option<String>) -> Result<Self, Error> {
        let home = variable("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| Error::Refused("HOME is unset".into()))?;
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
        let root = checkout.as_ref().map(|d| d.path().to_owned());
        let mut facts = inspect_locked(root.clone(), links, adapter, false)?;
        check_plan(&facts)?;
        let source = Source::select(root, layout, &facts.checkout)?;
        let revision = git(&source.root, &["rev-parse", source.revision])?;
        let original = super::relocate::original(&facts)?;
        let legacy = facts.settings.migration.as_deref().map(read).transpose()?;
        let config = if links {
            String::new()
        } else {
            let text = match &original {
                Some(s) => s.clone(),
                None => source.text(Path::new("config/orchestration.toml.example"))?,
            };
            prepare(&facts.settings, &text, legacy.as_deref())?
        };
        configure(&mut facts, &config, original.as_deref())?;
        Ok(Self {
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
        let layout = &self.facts.layout;
        let _lock = Lock::acquire(layout.claude().join(".orch-install.lock"))?;
        super::relocate::validate(layout)?;
        let _new = Lock::acquire(layout.orch.join("setup/install.lock"))?;
        let (facts, source) = self.recheck(config)?;
        let installed = super::relocate::pause(&facts)
            .and_then(|()| self.install(&facts, &source, config, &mut progress));
        let resumed = super::relocate::resume(&facts);
        installed.and(resumed)?;
        if facts.links_only {
            return Ok(());
        }
        self.verify_guards()
    }
    fn recheck(&self, config: &str) -> Result<(Facts, Source), Error> {
        let layout = &self.facts.layout;
        let root = self.checkout.as_ref().map(|d| d.path().to_owned());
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
fn configure(facts: &mut Facts, text: &str, original: Option<&str>) -> Result<(), Error> {
    if facts.links_only {
        return Ok(());
    }
    let parsed = super::Settings::parse(facts.settings.path.clone(), text)?;
    super::registration::configure(
        &mut facts.integration,
        &facts.layout,
        &facts.settings.path,
        text,
    )?;
    facts.settings.needs_write = original != Some(text);
    facts.settings.families = parsed.families;
    facts.settings.placeholders = parsed.placeholders;
    for key in [
        "ORCH_HERDR_BIN",
        "ORCH_HERDR_SOCKET",
        "ORCH_PATH",
        "ORCH_LEGACY_MAP_REPO",
        "ORCH_PR_AUTHOR",
    ] {
        if let Some(value) = variable(key) {
            facts.settings.placeholders.insert(key.into(), value);
        }
    }
    Ok(())
}
mod repair;
pub(crate) use repair::repair;
mod undo;
pub(crate) use undo::undo;

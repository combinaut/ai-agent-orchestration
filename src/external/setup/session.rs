use super::{
    Error, Facts, Path, PathBuf, Source, apply, child, fs, git, inspect_locked, layout, machine,
    read, settings, variable,
};
use crate::domain::setup::{Action, config::prepare, plan};
use std::os::unix::fs::symlink;

struct Lock(PathBuf);
impl Lock {
    fn acquire(path: PathBuf) -> Result<Self, Error> {
        fs::create_dir_all(apply::parent(&path)?)?;
        if machine::lock(&path)?.is_some() {
            return Err(Error::Refused("another install is running".into()));
        }
        if path.is_symlink() {
            fs::remove_file(&path)?;
        }
        symlink(std::process::id().to_string(), &path)?;
        Ok(Self(path))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        if fs::read_link(&self.0).is_ok_and(|p| p == Path::new(&std::process::id().to_string())) {
            let _ = fs::remove_file(&self.0);
        }
    }
}

pub(crate) struct Session {
    pub facts: Facts,
    pub config: String,
    original: Option<String>,
    checkout: Option<tempfile::TempDir>,
    revision: String,
}

fn stage(repo: &Path) -> Result<Option<tempfile::TempDir>, Error> {
    if repo.join(".git").exists() {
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
    let dir = tempfile::tempdir_in(root)?;
    let url = variable("ORCH_REPO_URL")
        .unwrap_or_else(|| "https://github.com/combinaut/ai-agent-orchestration.git".into());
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
        if machine::lock(&layout.claude().join(".orch-install.lock"))?.is_some()
            || links && !layout.claude().join(".orch-links").is_file()
        {
            return Err(Error::Refused("install locked or missing manifest".into()));
        }
        machine::preflight()?;
        Self::load(&layout, links, adapter)
    }
    fn load(layout: &super::Layout, links: bool, adapter: Option<String>) -> Result<Self, Error> {
        let checkout = stage(&layout.repo)?;
        let root = checkout.as_ref().map(|d| d.path().to_owned());
        let facts = inspect_locked(root.clone(), links, adapter, false)?;
        check_plan(&facts)?;
        let source = Source::select(root, layout, &facts.checkout)?;
        let revision = git(&source.root, &["rev-parse", source.revision])?;
        let original = facts
            .settings
            .path
            .is_file()
            .then(|| read(&facts.settings.path))
            .transpose()?;
        let config = if links {
            String::new()
        } else {
            let old = facts.settings.migration.as_deref().map(read).transpose()?;
            let text = match &original {
                Some(s) => s.clone(),
                None => source.text(Path::new("config/orchestration.toml.example"))?,
            };
            prepare(&layout.home, &text, old.as_deref())?
        };
        Ok(Self {
            facts,
            config,
            original,
            checkout,
            revision,
        })
    }

    pub(crate) fn actions(&self, config: &str) -> Vec<Action> {
        let mut actions = plan(&self.facts);
        let path = &self.facts.settings.path;
        if !self.facts.links_only
            && self.original.as_deref() != Some(config)
            && !actions.contains(&Action::Write(path.clone()))
        {
            actions.push(Action::Write(path.clone()));
        }
        actions
    }

    pub(crate) fn apply(
        &self,
        config: &str,
        mut progress: impl FnMut(usize, &Action) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let layout = &self.facts.layout;
        let _lock = Lock::acquire(layout.claude().join(".orch-install.lock"))?;
        let (facts, source) = self.recheck()?;
        self.install(&facts, &source, config, &mut progress)
    }
    fn recheck(&self) -> Result<(Facts, Source), Error> {
        let layout = &self.facts.layout;
        let root = self.checkout.as_ref().map(|d| d.path().to_owned());
        let adapter = if self.facts.settings.herdr {
            "herdr"
        } else {
            "none"
        };
        let facts = inspect_locked(
            root.clone(),
            self.facts.links_only,
            Some(adapter.into()),
            true,
        )?;
        let source = Source::select(root, layout, &facts.checkout)?;
        let current = facts
            .settings
            .path
            .is_file()
            .then(|| read(&facts.settings.path))
            .transpose()?;
        if current != self.original
            || facts.layout.repo != layout.repo
            || plan(&facts) != plan(&self.facts)
            || git(&source.root, &["rev-parse", source.revision])? != self.revision
        {
            return Err(Error::Refused(
                "installation changed; review setup again".into(),
            ));
        }
        Ok((facts, source))
    }
    fn install(
        &self,
        facts: &Facts,
        source: &Source,
        config: &str,
        progress: &mut impl FnMut(usize, &Action) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let actions = self.actions(config);
        let mut writer = apply::Writer::new(facts, &actions, config)?;
        for (index, action) in actions.iter().enumerate() {
            progress(index, action)?;
            match action {
                Action::Clone(path) => {
                    fs::create_dir_all(apply::parent(path)?)?;
                    fs::rename(&source.root, path)?;
                }
                Action::Update(path) => {
                    git(path, &["merge", "-q", "--ff-only", self.revision.trim()])?;
                }
                _ => writer
                    .execute(action)
                    .map_err(|e| Error::Probe(format!("{action}: {e}")))?,
            }
        }
        Ok(())
    }
}

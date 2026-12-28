use super::{BTreeMap, Error, Facts, Path, PathBuf, child, fs, read, variable};
use crate::domain::setup::{Action, System, documents};
use std::{
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    process::Output,
};
mod backup;
pub(super) use backup::available_path;
mod herdr;
mod inputs;
pub(super) mod unlink;
pub(crate) use herdr::radar_choice;
pub(super) mod keys;
pub(super) mod services;

pub(super) fn parent(p: &Path) -> Result<&Path, Error> {
    p.parent()
        .ok_or_else(|| Error::Refused(format!("invalid path {}", p.display())))
}

pub(super) fn check(tool: &str, result: &Output) -> Result<(), Error> {
    if !result.status.success() {
        return Err(Error::Probe(format!(
            "{tool}: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(())
}

pub(super) fn run(name: &Path, args: &[&str]) -> Result<String, Error> {
    let result = child::run(name, |c| c.args(args))?;
    check(&name.display().to_string(), &result)?;
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

#[derive(Debug)]
pub(super) struct Published {
    pub(super) path: PathBuf,
    pub(super) backup: Option<PathBuf>,
    pub(super) hash: String,
}

pub(super) struct Writer<'a> {
    pub(super) facts: &'a Facts,
    pub(super) original: Option<&'a str>,
    pub(super) published: Option<Published>,
    pub(super) record: Option<super::uninstall::Record>,
    files: BTreeMap<PathBuf, String>,
    pub(super) backup: PathBuf,
    pub(super) saved: Vec<(PathBuf, PathBuf)>,
    merged: bool,
    pub(super) notice: Option<String>,
    pub(super) copies: BTreeMap<PathBuf, PathBuf>,
    modes: BTreeMap<PathBuf, u32>,
}

impl<'a> Writer<'a> {
    pub(super) fn new(facts: &'a Facts, actions: &[Action], config: &str) -> Result<Self, Error> {
        let stamp = jiff::Timestamp::now().strftime("%Y%m%d%H%M%S");
        let backup = facts.layout.orch.join(format!("setup/backups/{stamp}"));
        let mut files = documents(facts, actions)?;

        files.insert(facts.settings.path.clone(), config.into());
        for (p, body) in &facts.settings.snippets {
            files.insert(facts.layout.orch.join(p), body.clone());
        }
        services::render(facts, actions, config, &mut files)?;
        Ok(Self {
            facts,
            original: None,
            published: None,
            files,
            backup,
            saved: vec![],
            record: None,
            merged: false,
            notice: None,
            copies: BTreeMap::new(),
            modes: BTreeMap::new(),
        })
    }

    pub(super) fn execute(&mut self, a: &Action) -> Result<(), Error> {
        match a {
            Action::Activate(_) => super::relocate::finish(self.facts, &self.backup)?,
            Action::CopyState(_) => super::relocate::migrate(&self.facts.layout)?,
            Action::Directory(p) => fs::create_dir_all(p)?,
            Action::Link(p, target) => Self::link(p, target)?,
            Action::Backup(p) => self.backup(p, false)?,
            Action::Relocate(p, dest) => self.relocate(p, dest)?,
            Action::Move(p, dest) => {
                if dest.try_exists()? || dest.is_symlink() {
                    return Err(Error::Refused(format!("{} exists", dest.display())));
                }
                fs::rename(p, dest)?;
            }
            Action::Remove(p) if p.is_symlink() || p.try_exists()? => self.save(p)?,
            Action::Write(p) => self.write(p)?,
            Action::Merge(p, _) if !self.merged => {
                self.write(p)?;
                self.merged = true;
            }
            Action::Register(p) => services::manage(self.facts, p, services::Mode::Register)?,
            Action::Stop(p) => services::manage(self.facts, p, services::Mode::Stop)?,
            Action::Restart(p) => services::manage(self.facts, p, services::Mode::Restart)?,
            Action::Plugin(p) => self.plugin(p)?,
            Action::UnlinkPlugin(id) => herdr::call(self.facts, &["plugin", "unlink", id])?,
            Action::StartSidebar => self.start_sidebar(false)?,
            Action::RetireRadar => self.start_sidebar(true)?,
            Action::Refuse(reason) => return Err(Error::Refused(reason.clone())),
            Action::InstallHerdrHook(_)
            | Action::Remove(_)
            | Action::Clone(_)
            | Action::Update(_)
            | Action::Merge(..) => (),
        }
        Ok(())
    }

    fn relocate(&mut self, p: &Path, dest: &Path) -> Result<(), Error> {
        super::relocate::transfer(&self.facts.layout, p, dest, &self.backup)?;
        let displaced = super::relocate::displaced(&self.facts.layout, dest, &self.backup)?;
        if displaced.exists() {
            self.saved.push((dest.into(), displaced));
        }
        Ok(())
    }
    fn link(p: &Path, target: &Path) -> Result<(), Error> {
        fs::create_dir_all(parent(p)?)?;
        symlink(target, p)?;
        Ok(())
    }

    fn reload(&mut self) {
        if herdr::call(self.facts, &["workspace", "list"]).is_err() {
            return;
        }
        if let Err(error) = herdr::call(self.facts, &["server", "reload-config"]) {
            self.notice = Some(format!(
                "Herdr did not reload its config. Run herdr server reload-config ({error})"
            ));
        }
    }
    fn write(&mut self, p: &Path) -> Result<(), Error> {
        if p == self.facts.layout.home.join(".local/bin/herdr") {
            return self.install_runtime(p);
        }
        if self.facts.integration.font.as_deref() == Some(p) {
            return self.font(p);
        }
        if let Some((path, _)) = &self.facts.integration.keys
            && p == path
        {
            return self.publish_keys(path, None, Self::reload);
        }
        if p.ends_with(".registered-revision") {
            self.files.insert(p.into(), services::revision(self.facts)?);
        }
        if let Some(original) = self.facts.settings.originals.get(p) {
            return self.personal(p, original.as_deref());
        }
        if let Some(change) = self.facts.settings.conversions.get(p) {
            return self.convert(p, change);
        }
        let dest = if p.is_symlink()
            && (p == self.facts.settings.path || self.facts.layout.hook_file(p))
        {
            p.canonicalize()?
        } else {
            p.into()
        };
        let body = self
            .files
            .remove(p)
            .ok_or_else(|| Error::Probe(format!("no content for {}", p.display())))?;

        let mode = backup::mode_for(self.facts, p);
        self.write_document(p, &dest, body.as_bytes(), mode)
    }
}
mod replace;

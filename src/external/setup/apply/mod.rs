use super::{BTreeMap, Error, Facts, Path, PathBuf, child, fs, read, variable};
use crate::domain::setup::{Action, System, documents};
use std::{
    io::Write,
    os::unix::fs::{PermissionsExt, symlink},
    process::Output,
};
mod backup;
mod herdr;
pub(super) use herdr::PYTHON_FIX;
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
            "{tool} ({}): {}",
            result.status,
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    Ok(())
}

fn run(name: &Path, args: &[&str]) -> Result<String, Error> {
    let result = child::run(name, |c| c.args(args))?;
    check(&name.display().to_string(), &result)?;
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

pub(super) struct Writer<'a> {
    facts: &'a Facts,
    files: BTreeMap<PathBuf, String>,
    backup: PathBuf,
    pub(super) saved: Vec<(PathBuf, PathBuf)>,
    log: super::relocate::Log,
    merged: bool,
    pub(super) notice: Option<String>,
    copies: BTreeMap<PathBuf, PathBuf>,
    modes: BTreeMap<PathBuf, u32>,
}

impl<'a> Writer<'a> {
    pub(super) fn new(facts: &'a Facts, actions: &[Action], config: &str) -> Result<Self, Error> {
        let stamp = jiff::Timestamp::now().strftime("%Y%m%d%H%M%S");
        let backup = facts.layout.orch.join(format!("setup/backups/{stamp}"));
        let mut files = documents(facts, actions)?;

        files.insert(facts.settings.path.clone(), config.into());
        for p in facts.settings.snippet_paths(&facts.layout.orch) {
            files.insert(p, "[guard]\nbig_repo = true\n".into());
        }
        services::render(facts, actions, config, &mut files)?;
        Ok(Self {
            facts,
            files,
            backup,
            saved: vec![],
            log: super::relocate::Log::open(&facts.layout)?,
            merged: false,
            notice: None,
            copies: BTreeMap::new(),
            modes: BTreeMap::new(),
        })
    }

    pub(super) fn execute(&mut self, a: &Action) -> Result<(), Error> {
        match a {
            Action::Activate(_) => super::relocate::finish(self.facts)?,
            Action::CopyState(_) => super::relocate::migrate(&self.facts.layout)?,
            Action::Directory(p) => fs::create_dir_all(p)?,
            Action::Link(p, target) => self.link(p, target)?,
            Action::Backup(p) => self.backup(p, false)?,
            Action::Relocate(p, dest) => super::relocate::transfer(&self.facts.layout, p, dest)?,
            Action::Move(p, dest) => {
                if dest.try_exists()? || dest.is_symlink() {
                    return Err(Error::Refused(format!("{} exists", dest.display())));
                }
                self.log.append(p, Some(dest), None, None)?;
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
            Action::Plugin(p) => herdr::plugin(self.facts, p)?,
            Action::UnlinkPlugin(id) => herdr::call(self.facts, &["plugin", "unlink", id])?,
            Action::StartSidebar => herdr::action(self.facts, "combinaut.agents", "start")?,
            Action::RetireRadar => herdr::retire(self.facts)?,
            Action::Refuse(reason) => return Err(Error::Refused(reason.clone())),
            Action::Remove(_) | Action::Clone(_) | Action::Update(_) | Action::Merge(..) => (),
        }
        Ok(())
    }

    fn link(&mut self, p: &Path, target: &Path) -> Result<(), Error> {
        fs::create_dir_all(parent(p)?)?;
        self.log.append(p, None, Some(target), None)?;
        symlink(target, p)?;
        Ok(())
    }

    fn reload(&mut self) {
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
        if let Some((path, body)) = &self.facts.integration.keys
            && p == path
        {
            self.replace(path, body.as_bytes(), 0o600)?;
            self.reload();
            return Ok(());
        }
        if p.ends_with(".registered-revision") {
            self.files.insert(p.into(), services::revision(self.facts)?);
        }
        if let Some(change) = self.facts.settings.conversions.get(p) {
            return self.convert(p, change);
        }
        let dest =
            if p.is_symlink() && (p == self.facts.settings.path || p.ends_with("settings.json")) {
                p.canonicalize()?
            } else {
                p.into()
            };
        let body = self
            .files
            .remove(p)
            .ok_or_else(|| Error::Probe(format!("no content for {}", p.display())))?;

        let mode = backup::mode_for(p);
        self.replace(&dest, body.as_bytes(), mode)
    }

    fn managed(&self, path: &Path) -> bool {
        let layout = &self.facts.layout;
        if path.starts_with(&layout.orch) {
            return path == layout.manifest() || path.ends_with("pr-tabs-host");
        }
        path != self.facts.settings.path
            && self.facts.integration.font.as_deref() != Some(path)
            && path != layout.home.join(".local/bin/herdr")
    }

    fn replace(&mut self, path: &Path, bytes: &[u8], default_mode: u32) -> Result<(), Error> {
        let dir = parent(path)?;
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(bytes)?;
        if !self.copies.contains_key(path) && (path.try_exists()? || path.is_symlink()) {
            self.backup(path, true)?;
        }
        let mode = self.modes.get(path).copied().unwrap_or(default_mode);
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode & 0o777))?;
        if self.managed(path) {
            self.log.append(
                path,
                self.copies.get(path).map(PathBuf::as_path),
                None,
                Some(bytes),
            )?;
        }
        if let Some(saved) = self.copies.remove(path) {
            if path.is_symlink() || fs::read(&saved)? != fs::read(path)? {
                return Err(Error::Refused(format!(
                    "{} changed during install",
                    path.display()
                )));
            }
            tmp.persist(path).map_err(|e| e.error)?;
        } else {
            tmp.persist_noclobber(path).map_err(|e| e.error)?;
        }
        Ok(())
    }
}

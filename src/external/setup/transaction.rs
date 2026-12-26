use super::{BTreeSet, Error, Facts, Layout, Path, PathBuf, apply, fs, relocate, uninstall};
use crate::domain::setup::Action;
use std::io;
mod failure;
mod files;
mod integrations;
use files::Change;
mod backup;
use backup::copy_tree;

#[derive(Default)]
pub(super) struct Transaction {
    changes: Vec<Change>,
    last: Option<String>,
    dirs: BTreeSet<PathBuf>,
    plugins: Vec<String>,
    services: BTreeSet<PathBuf>,
    pub(super) record: uninstall::Record,
}

impl Transaction {
    pub(super) fn begin(facts: &Facts, backup: &Path) -> Result<Self, Error> {
        let l = &facts.layout;
        let mut tx = Self {
            record: uninstall::Record::load(&l.orch)?,
            ..Self::default()
        };
        tx.remember_dirs(backup);
        tx.remember_dirs(&l.orch.join("setup/journal"));
        let pending = crate::external::sidebar::pending_sidebar(&l.orch);
        tx.preserve(&pending)?;
        tx.preserve(&uninstall::path(&l.orch))?;
        if facts.settings.herdr {
            tx.herdr_config(l)?;
        }
        if facts.switching || !facts.relocation.is_empty() {
            tx.aliases(l)?;
        }
        if super::relocating(facts) {
            fs::create_dir_all(apply::parent(backup)?)?;
            fs::create_dir(backup)?;
            for old in facts
                .relocation
                .iter()
                .map(|(p, _)| p)
                .chain(&facts.settings.migration)
            {
                let rel = old.strip_prefix(l.claude()).map_err(io::Error::other)?;
                copy_tree(old, &backup.join(rel), true)?;
            }
        }
        tx.record.prepare(facts)?;
        Ok(tx)
    }

    fn aliases(&mut self, l: &Layout) -> Result<(), Error> {
        let journal = l.orch.join("setup/journal");
        for name in ["services", "restart", "complete", "monitor"] {
            self.missing(&journal.join(name));
        }
        for name in relocate::DIRS {
            self.remember_dirs(&l.orch.join(name));
        }
        self.remember_dirs(&l.orch.join("reports"));
        for (old, dest) in relocate::candidates(l)? {
            if fs::read_link(&old).ok().as_ref() == Some(&dest) {
                self.record.existing_links.insert(old.clone());
            }
            self.missing(&old);
            self.missing(&journal.join(old.strip_prefix(l.claude()).map_err(io::Error::other)?));
            self.remember_dirs(apply::parent(&dest)?);
        }
        Ok(())
    }

    fn preserve(&mut self, p: &Path) -> Result<(), Error> {
        if p.is_file() {
            return self.snapshot(p);
        }
        self.missing(p);
        Ok(())
    }

    fn missing(&mut self, p: &Path) {
        self.remember_dirs(p.parent().unwrap_or(p));
        if !p.is_symlink() && !p.exists() {
            self.changes.push(Change::Created(p.into()));
        }
    }

    fn remember_dirs(&mut self, p: &Path) {
        self.dirs.extend(
            p.ancestors()
                .take_while(|a| !a.exists() && !a.is_symlink())
                .map(Path::to_owned),
        );
    }

    pub(super) fn before(&mut self, f: &Facts, a: &Action) -> Result<(), Error> {
        match a {
            Action::Directory(p) => self.remember_dirs(p),
            Action::Link(p, _) | Action::Write(p) | Action::Merge(p, _) | Action::Clone(p) => {
                self.remember_dirs(apply::parent(p)?);
            }
            Action::CopyState(p) => self.copy_state(&f.layout, p)?,
            Action::Relocate(old, new) if relocate::pair(&f.layout, old, new) => {
                self.save_pair(old, new)?;
            }

            _ => (),
        }
        Ok(())
    }

    pub(super) fn applied(
        &mut self,
        a: &Action,
        source: &Path,
        writer: &mut apply::Writer<'_>,
    ) -> Result<(), Error> {
        self.last = Some(a.to_string().replace('\t', " "));
        self.writes(writer);
        match a {
            Action::Clone(p) => self.changes.push(Change::Move(p.clone(), source.into())),
            Action::Move(p, d) => self.changes.push(Change::Move(d.clone(), p.clone())),
            Action::Relocate(p, d) if !self.pair_saved(p) => {
                self.changes.push(Change::Move(d.clone(), p.clone()));
            }
            Action::Link(p, _) => self.changes.push(Change::Created(p.clone())),
            Action::Plugin(p) => self.plugins.push(uninstall::id(p)?),
            Action::RetireRadar => self.plugins.push("hhdebb.herdr-radar".into()),
            Action::UnlinkPlugin(id) => self.plugins.push(id.clone()),
            Action::Register(p) | Action::Restart(p) | Action::Stop(p) => {
                self.services.insert(p.clone());
            }
            _ => (),
        }
        Ok(())
    }

    pub(super) fn rollback(self, f: &Facts, backup: &Path) -> Result<Option<String>, Error> {
        let (mut errors, kept) = self.revert_integrations(f);
        let notice = (!kept.is_empty()).then(|| apply::unlink::instruction(&kept));
        self.restore_files(&mut errors);
        self.resume_services(f, &mut errors);
        if !errors.is_empty() {
            if backup.is_dir() {
                errors.push(format!("Backups at {}.", backup.display()));
            }
            errors.extend(notice);
            return Err(Error::Probe(format!(
                "Incomplete rollback. {}",
                errors.join(" ")
            )));
        }
        if backup.exists() {
            fs::remove_dir_all(backup)?;
        }
        self.remove_dirs()?;
        Ok(notice)
    }

    fn restore_files(&self, errors: &mut Vec<String>) {
        for change in self.changes.iter().rev() {
            let Err(e) = change.revert() else {
                continue;
            };
            if matches!(change, Change::Published(_)) {
                errors.push(e.to_string());
                return;
            }
            errors.push(format!("{change:?}: {e}"));
        }
    }

    fn remove_dirs(&self) -> Result<(), Error> {
        for dir in self.dirs.iter().rev() {
            match fs::remove_dir(dir) {
                Ok(()) => (),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
                    ) => {}
                Err(e) => return Err(Error::Read(dir.clone(), e)),
            }
        }
        Ok(())
    }
}

#[test]
fn backup_skips_vanished_source() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("backup");
    copy_tree(&tmp.path().join("gone"), &dest, true).unwrap();
    assert!(!dest.exists());
}

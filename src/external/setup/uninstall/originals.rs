use super::{
    Action, BTreeMap, Deserialize, Error, Facts, Path, PathBuf, Record, Serialize, apply, fs, io,
};
use crate::external::setup::{herdr_hook, transaction::copy_tree};
use std::{collections::BTreeSet, os::unix::fs::PermissionsExt};

#[derive(Serialize, Deserialize)]
pub(super) struct Legacy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) checkout: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) commit: Option<String>,
    pub(super) originals: BTreeMap<PathBuf, PathBuf>,
    pub(super) links: BTreeMap<PathBuf, PathBuf>,
    pub(super) plugins: BTreeMap<String, PathBuf>,
    pub(super) running: Vec<PathBuf>,
}

impl Legacy {
    pub(super) fn outside(&self, home: &Path) -> Option<(&PathBuf, &PathBuf)> {
        self.originals.iter().find(|(p, _)| !p.starts_with(home))
    }

    pub(super) fn capture(
        record: &Record,
        f: &Facts,
        backup: &Path,
        checkout: PathBuf,
    ) -> Result<Self, Error> {
        fs::create_dir_all(backup)?;
        fs::set_permissions(backup, fs::Permissions::from_mode(0o700))?;
        let mut originals = migrated(f, backup)?;
        for path in files(record, f)? {
            if originals.contains_key(&path) || path.starts_with(&f.layout.orch) || !path.is_file()
            {
                continue;
            }
            let file = path.canonicalize()?;
            if originals.contains_key(&file) || file.starts_with(&f.layout.orch) {
                continue;
            }
            let saved = backup.join("originals").join(originals.len().to_string());
            copy_tree(&file, &saved, false)?;
            originals.insert(file, saved);
        }
        Ok(Self {
            commit: Self::revision(&checkout)?,
            checkout: Some(checkout),
            originals,
            links: record.links.clone(),
            plugins: record.plugins.clone(),
            running: f
                .units
                .services
                .iter()
                .filter(|(_, on)| **on)
                .map(|(p, _)| p.clone())
                .collect(),
        })
    }
}

fn migrated(f: &Facts, backup: &Path) -> Result<BTreeMap<PathBuf, PathBuf>, Error> {
    let mut originals = BTreeMap::new();
    for old in f
        .relocation
        .iter()
        .map(|(p, _)| p)
        .chain(&f.settings.migration)
    {
        let rel = old
            .strip_prefix(f.layout.claude())
            .map_err(io::Error::other)?;
        originals.insert(old.clone(), backup.join(rel));
    }
    Ok(originals)
}

fn files(record: &Record, f: &Facts) -> Result<BTreeSet<PathBuf>, Error> {
    let mut files: BTreeSet<_> = record
        .files
        .keys()
        .chain(record.blocks.keys())
        .cloned()
        .collect();
    files.extend([
        f.layout.claude_settings(),
        f.layout.codex.join("hooks.json"),
        f.layout.codex.join("config.toml"),
        apply::keys::path(&f.layout.home),
    ]);
    for action in crate::domain::setup::plan(f) {
        match action {
            Action::Write(p) | Action::Merge(p, _) | Action::Remove(p) | Action::Backup(p)
                if !p.is_symlink() =>
            {
                files.insert(p);
            }
            Action::InstallHerdrHook(hook) => {
                files.extend(herdr_hook::target(&f.layout, hook)?.files);
            }
            _ => (),
        }
    }
    Ok(files)
}

impl Record {
    pub(super) fn restores(&self, path: &Path, restoring: bool) -> bool {
        restoring
            && self.legacy.as_ref().is_some_and(|legacy| {
                legacy.originals.contains_key(path) || legacy.links.contains_key(path)
            })
    }

    pub(in crate::external::setup) fn restore_notice(
        &self,
        home: &Path,
        notes: &mut Vec<String>,
    ) -> &'static str {
        let Some(old) = &self.legacy else {
            return "";
        };
        if let Some((path, _)) = old.outside(home) {
            notes.push(format!(
                "Uninstall cannot restore {} outside HOME. Keep the backup for manual recovery.",
                path.display()
            ));
            return "";
        }
        if old.originals.is_empty() || !old.originals.values().all(|p| p.exists()) {
            return "";
        }
        " and restoration"
    }

    pub(in crate::external::setup) fn original(
        &self,
        path: &Path,
        backup: &Path,
    ) -> Option<PathBuf> {
        let saved = self.legacy.as_ref()?.originals.get(path)?;
        saved
            .starts_with(backup.join("originals"))
            .then(|| saved.clone())
    }
}

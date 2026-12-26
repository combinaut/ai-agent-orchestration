use super::{BTreeMap, Error, Facts, Path, PathBuf, apply, fs, io, relocate, required_home};
use crate::domain::setup::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
mod binary;
mod blocks;
mod checkout;
mod codex;
mod herdr_hooks;
mod legacy;
mod originals;
mod services;
use binary::direct_binary;
pub(super) use binary::record_current;
mod remove;
mod shared;
pub(crate) use remove::Plan;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Record {
    #[serde(skip)]
    pub(super) existing_links: super::BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy: Option<originals::Legacy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "super::BTreeSet::is_empty")]
    releases: super::BTreeSet<PathBuf>,
    links: BTreeMap<PathBuf, PathBuf>,
    files: BTreeMap<PathBuf, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    tools: BTreeMap<String, PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replacing: Option<(PathBuf, String)>,
    services: super::BTreeSet<PathBuf>,
    #[serde(skip)]
    pub(super) prior_keys: String,
    plugins: BTreeMap<String, PathBuf>,
    blocks: BTreeMap<PathBuf, Vec<String>>,
    #[serde(default, skip_serializing_if = "super::BTreeSet::is_empty")]
    created_blocks: super::BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sidebar_tables: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hooks: Option<shared::Hooks>,

    #[serde(default)]
    profiles: BTreeMap<PathBuf, shared::Hooks>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    codex_guards: BTreeMap<PathBuf, bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_hooks: Option<(String, shared::Hooks)>,
    sidebar: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "super::BTreeSet::is_empty")]
    pub(super) herdr_claude: super::BTreeSet<PathBuf>,
    #[serde(default, skip_serializing_if = "super::BTreeSet::is_empty")]
    pub(super) herdr_codex: super::BTreeSet<PathBuf>,
}

pub(super) fn digest(p: &Path) -> io::Result<String> {
    use std::io::{BufRead, BufReader};
    let mut reader = BufReader::new(fs::File::open(p)?);
    let mut hasher = Sha256::new();
    loop {
        let bytes = reader.fill_buf()?;
        if bytes.is_empty() {
            break;
        }
        let n = bytes.len();
        hasher.update(bytes);
        reader.consume(n);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub(super) fn id(p: &Path) -> Result<String, Error> {
    let name = p
        .file_name()
        .and_then(|v| v.to_str())
        .and_then(|s| s.strip_suffix("-plugin"))
        .ok_or_else(|| Error::Probe("Unknown plugin".into()))?;
    Ok(format!("combinaut.{name}"))
}

pub(super) fn path(root: &Path) -> PathBuf {
    root.join("setup/install.json")
}

fn kit_plugins(f: &Facts) -> impl Iterator<Item = (String, PathBuf)> {
    crate::domain::setup::PLUGINS
        .into_iter()
        .filter_map(|name| {
            let id = format!("combinaut.{name}");
            let path = f.layout.repo.join(format!("env/herdr/{name}-plugin"));
            (f.integration.plugins.get(&id) == Some(&format!("local:{}", path.display())))
                .then_some((id, path))
        })
}

impl Record {
    pub(super) fn load(root: &Path) -> Result<Self, Error> {
        let p = path(root);
        if root.is_symlink() || root.join("setup").is_symlink() || p.is_symlink() {
            return Err(Error::Refused("Check the installation record path.".into()));
        }
        if !p.try_exists()? {
            return Ok(Self::default());
        }
        let mut record: Self = serde_json::from_slice(&fs::read(p)?).map_err(io::Error::other)?;
        if let Some((path, hash)) = record.replacing.take()
            && shared::regular(&path)
            && digest(&path)? == hash
        {
            record.files.insert(path, hash);
        }
        record.recover_hooks()?;
        Ok(record)
    }

    pub(super) fn track(&mut self, f: &Facts, a: &Action) -> Result<(), Error> {
        match a {
            Action::Link(p, target) | Action::Relocate(p, target) => {
                self.links.insert(p.clone(), target.clone());
            }
            Action::Clone(p)
                if p.parent() == Some(&f.layout.orch.canonicalize()?.join("releases")) =>
            {
                self.releases.insert(p.clone());
            }
            Action::Register(p) => self.register(f, p)?,
            Action::Plugin(p) => {
                self.plugins.insert(id(p)?, p.clone());
            }
            Action::Activate(_) => self.aliases(f)?,
            _ => return Ok(()),
        }
        self.save(f)
    }

    fn aliases(&mut self, f: &Facts) -> Result<(), Error> {
        for (p, d) in relocate::candidates(&f.layout)? {
            if !self.existing_links.contains(&p) && relocate::available(&f.layout, &d)? {
                self.links.insert(p, d);
            }
        }
        Ok(())
    }

    pub(super) fn prepare(&mut self, f: &Facts, backup: &Path) -> Result<(), Error> {
        self.adopt(f, backup)?;
        let l = &f.layout;
        if !f.links_only {
            self.tools.extend(
                ["claude", "gh"]
                    .into_iter()
                    .filter_map(|name| tool(&l.orch, name).map(|bin| (name.into(), bin))),
            );
            if f.settings.herdr && super::integrations::configured_herdr(&l.home).is_none() {
                self.tools
                    .insert("herdr".into(), super::herdr_binary(&l.home));
            }
        }
        if let Some(bin) = direct_binary(l)? {
            self.files.insert(bin.clone(), digest(&bin)?);
        }
        if f.switching {
            let old = l.claude().join("worker-reports");
            if !old.is_symlink() && !old.try_exists()? {
                self.links.insert(old, l.orch.join("reports"));
            }
        }
        if f.settings.herdr && !f.links_only {
            self.plugins.extend(kit_plugins(f));
            let config = apply::keys::path(&l.home);
            self.track_sidebar(&config)?;
        }
        self.save(f)
    }

    pub(super) fn save(&self, f: &Facts) -> Result<(), Error> {
        self.save_at(&f.layout.orch)
    }
    fn save_at(&self, root: &Path) -> Result<(), Error> {
        let p = path(root);
        let bytes = serde_json::to_vec(&self).map_err(io::Error::other)?;
        if fs::read(&p).ok() == Some(bytes.clone()) {
            return Ok(());
        }
        let mut file = tempfile::NamedTempFile::new_in(apply::parent(&p)?)?;
        file.write_all(&bytes)?;
        file.persist(p).map_err(|e| e.error)?;
        Ok(())
    }
}

mod tools;
mod writing;
pub(super) use tools::tool;

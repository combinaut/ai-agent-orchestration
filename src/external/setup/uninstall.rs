use super::{BTreeMap, Error, Facts, Path, PathBuf, apply, fs, io, relocate, required_home};
use crate::domain::setup::{Action, Herdr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
mod blocks;
mod codex;
mod herdr_hooks;
mod legacy;
mod services;

mod binary;
pub(super) use binary::binary_current;
use binary::direct_binary;
mod remove;
mod shared;
pub(crate) use remove::Plan;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Record {
    #[serde(skip)]
    pub(super) existing_links: super::BTreeSet<PathBuf>,
    links: BTreeMap<PathBuf, PathBuf>,
    files: BTreeMap<PathBuf, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replacing: Option<(PathBuf, String)>,
    services: super::BTreeSet<PathBuf>,
    #[serde(skip)]
    pub(super) prior_keys: String,
    plugins: BTreeMap<String, PathBuf>,
    blocks: BTreeMap<PathBuf, Vec<String>>,
    hooks: Option<shared::Hooks>,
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

fn digest(p: &Path) -> io::Result<String> {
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

    pub(super) fn prepare(&mut self, f: &Facts) -> Result<(), Error> {
        self.adopt(f)?;
        let l = &f.layout;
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
            let config = apply::keys::path(&l.home);
            self.sidebar = Some(if config.is_file() {
                config.canonicalize()?
            } else {
                config.clone()
            });
            if config.is_file() {
                self.sections(config.canonicalize()?, &fs::read_to_string(config)?);
            }
        }
        self.save(f)
    }

    pub(super) fn save(&self, f: &Facts) -> Result<(), Error> {
        let p = path(&f.layout.orch);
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

impl Record {
    pub(super) fn writing(
        &mut self,
        f: &Facts,
        path: &Path,
        bytes: &[u8],
        existing: bool,
    ) -> Result<(), Error> {
        let l = &f.layout;
        if path.starts_with(&l.orch)
            || path == f.settings.path
            || path == l.home.join(".local/bin/herdr")
            || f.settings.conversions.contains_key(path)
            || f.settings.originals.contains_key(path)
        {
            return Ok(());
        }
        let file = apply::parent(path)?.canonicalize()?.join(
            path.file_name()
                .ok_or_else(|| Error::Refused("Missing filename".into()))?,
        );
        let settings = l.claude_settings();
        if path == settings || settings.is_symlink() && settings.canonicalize()? == file {
            self.hooks(f, file, bytes, !existing)?;
        } else if path == l.codex.join("hooks.json") {
            self.codex_guards.entry(file).or_insert(!existing);
        } else if path == apply::keys::path(&l.home)
            || path == l.codex_rules()
            || f.integration.keys.as_ref().is_some_and(|(p, _)| p == path)
            || !path.starts_with(l.plugin()) && path.extension().is_some_and(|e| e == "md")
        {
            self.sections(file, std::str::from_utf8(bytes).map_err(io::Error::other)?);
        } else {
            self.replacing = self
                .files
                .insert(file.clone(), hex::encode(Sha256::digest(bytes)))
                .map(|hash| (file, hash));
        }
        self.save(f)?;
        self.replacing = None;
        self.prior_hooks = None;
        Ok(())
    }
}

use super::{BTreeMap, Error, Facts, Path, PathBuf, apply, fs, io, relocate, required_home};
use crate::domain::setup::{Action, Herdr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
mod remove;
mod shared;
pub(crate) use remove::Plan;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Record {
    #[serde(skip)]
    pub(super) existing_links: super::BTreeSet<PathBuf>,
    links: BTreeMap<PathBuf, PathBuf>,
    files: BTreeMap<PathBuf, String>,
    services: super::BTreeSet<PathBuf>,
    #[serde(skip)]
    pub(super) prior_keys: String,
    #[serde(skip)]
    merged: bool,
    plugins: BTreeMap<String, PathBuf>,
    blocks: BTreeMap<PathBuf, Vec<String>>,
    hooks: Option<shared::Hooks>,
    #[serde(skip)]
    originals: BTreeMap<PathBuf, PathBuf>,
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

fn path(root: &Path) -> PathBuf {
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
        Ok(serde_json::from_slice(&fs::read(p)?).map_err(io::Error::other)?)
    }

    pub(super) fn track(
        &mut self,
        f: &Facts,
        a: &Action,
        saved: &[(PathBuf, PathBuf)],
    ) -> Result<(), Error> {
        for (p, d) in saved {
            self.originals.entry(p.clone()).or_insert_with(|| d.clone());
        }
        match a {
            Action::Link(p, target) | Action::Relocate(p, target) => {
                self.links.insert(p.clone(), target.clone());
            }
            Action::Register(p) => {
                self.services.insert(p.canonicalize()?);
            }
            Action::Plugin(p) => {
                self.plugins.insert(id(p)?, p.clone());
            }
            Action::UnlinkPlugin(id) => {
                self.plugins.remove(id);
            }
            Action::Merge(p, _) if !self.merged => {
                self.hooks(f, p)?;
                self.merged = true;
            }
            Action::Write(p) => self.written(f, p)?,
            Action::Activate(_) => {
                self.links.extend(
                    relocate::candidates(&f.layout)?
                        .into_iter()
                        .filter(|(p, d)| {
                            !self.existing_links.contains(p)
                                && fs::read_link(p).ok().as_ref() == Some(d)
                        }),
                );
            }
            _ => (),
        }
        Ok(())
    }

    fn written(&mut self, f: &Facts, p: &Path) -> Result<(), Error> {
        let l = &f.layout;
        if p.starts_with(&l.orch)
            || p == f.settings.path
            || p == l.home.join(".local/bin/herdr")
            || f.settings.conversions.contains_key(p)
            || f.settings.originals.contains_key(p)
        {
            return Ok(());
        }
        if f.integration
            .keys
            .as_ref()
            .is_some_and(|(path, _)| p == path)
        {
            return Ok(());
        }
        if !p.starts_with(l.plugin()) && p.extension().is_some_and(|e| e == "md") {
            return self.sections(p);
        }
        if !self.originals.contains_key(p) || self.files.contains_key(p) {
            self.files.insert(p.canonicalize()?, digest(p)?);
        }
        Ok(())
    }

    pub(super) fn save(mut self, f: &Facts) -> Result<(), Error> {
        let l = &f.layout;
        let bin = l.home.join(".local/bin/orch");
        if !bin.is_symlink()
            && bin.is_file()
            && bin.canonicalize()? == l.executable.canonicalize()?
        {
            self.files.insert(bin.canonicalize()?, digest(&bin)?);
        }
        if f.settings.herdr && !f.links_only {
            let config = apply::keys::path(&l.home);
            if config.is_file() {
                self.sections(&config.canonicalize()?)?;
            }
        }
        let p = path(&l.orch);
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

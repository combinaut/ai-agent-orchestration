use super::{BTreeMap, Error, Facts, Path, PathBuf, apply, fs, io, relocate, required_home};
use crate::domain::setup::{Action, Herdr};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
mod blocks;
mod legacy;

fn direct_binary(l: &super::Layout) -> Result<Option<PathBuf>, Error> {
    let bin = l.home.join(".local/bin/orch");
    if !bin.is_symlink() && bin.is_file() && bin.canonicalize()? == l.executable.canonicalize()? {
        return Ok(Some(bin.canonicalize()?));
    }
    Ok(None)
}

pub(super) fn binary_current(l: &super::Layout) -> Result<bool, Error> {
    let Some(bin) = direct_binary(l)? else {
        return Ok(true);
    };
    Ok(Record::load(&l.orch)?.files.get(&bin) == Some(&digest(&bin)?))
}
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
    plugins: BTreeMap<String, PathBuf>,
    blocks: BTreeMap<PathBuf, Vec<String>>,
    hooks: Option<shared::Hooks>,
    sidebar: Option<PathBuf>,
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
        Ok(serde_json::from_slice(&fs::read(p)?).map_err(io::Error::other)?)
    }

    pub(super) fn track(&mut self, f: &Facts, a: &Action) -> Result<(), Error> {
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
        let settings = l.claude().join("settings.json");
        let keys = apply::keys::path(&l.home);
        if path == settings || settings.is_symlink() && settings.canonicalize()? == file {
            self.hooks(f, file, bytes, !existing)?;
        } else if path == keys
            || f.integration.keys.as_ref().is_some_and(|(p, _)| p == path)
            || !path.starts_with(l.plugin()) && path.extension().is_some_and(|e| e == "md")
        {
            self.sections(file, std::str::from_utf8(bytes).map_err(io::Error::other)?);
        } else if !existing || self.files.contains_key(&file) {
            self.files.insert(file, hex::encode(Sha256::digest(bytes)));
        }
        self.save(f)
    }
}

mod codex;
use crate::domain::remote::chat::{Binding, Runtime};
use rustix::fs::{Dir, Mode, OFlags, open, openat};
use std::{
    fs::File,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

fn directory(file: &File, name: &str) -> Option<File> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW;
    openat(file, name, flags, Mode::empty())
        .ok()
        .map(File::from)
}

fn root(path: &Path) -> Option<File> {
    if !path.is_absolute() {
        return None;
    }
    let mut file = File::from(open("/", OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()).ok()?);
    for part in path.components().skip(1) {
        let Component::Normal(name) = part else {
            return None;
        };
        file = directory(&file, name.to_str()?)?;
    }
    Some(file)
}

fn regular(dir: &File, name: &str) -> Option<File> {
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOFOLLOW;
    let file = File::from(openat(dir, name, flags, Mode::empty()).ok()?);
    let meta = file.metadata().ok()?;
    (meta.is_file() && meta.nlink() == 1).then_some(file)
}

fn claude(base: &Path, sid: &str) -> Option<File> {
    let projects = directory(&root(base)?, "projects")?;
    let mut found = None;
    let file = format!("{sid}.jsonl");
    for entry in Dir::read_from(&projects).ok()? {
        let entry = entry.ok()?;
        let Ok(name) = entry.file_name().to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(dir) = directory(&projects, name) else {
            continue;
        };
        if let Some(log) = regular(&dir, &file)
            && found.replace(log).is_some()
        {
            return None;
        }
    }
    found
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub home: std::sync::Arc<str>,
    pub binding: Binding,
    pub root: PathBuf,
}

pub(super) enum Failure {
    Unavailable,
    HeaderLimit,
}

impl Source {
    pub(super) fn open(&self) -> Result<File, Failure> {
        let file = self.locate().ok_or(Failure::Unavailable)?;
        match self.binding.runtime {
            Runtime::Codex => codex::verify(file, &self.binding.session),
            Runtime::Claude | Runtime::Agy => Ok(file),
        }
    }

    fn locate(&self) -> Option<File> {
        match self.binding.runtime {
            Runtime::Claude => claude(&self.root, &self.binding.session),
            Runtime::Agy => {
                let mut dir = root(&self.root)?;
                for name in ["brain", &self.binding.session, ".system_generated", "logs"] {
                    dir = directory(&dir, name)?;
                }
                regular(&dir, "transcript_full.jsonl")
            }
            Runtime::Codex => codex::locate(&self.root, &self.binding.session),
        }
    }
}

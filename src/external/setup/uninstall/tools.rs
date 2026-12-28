use super::{Path, PathBuf, Record};

pub(in crate::external::setup) fn tool(root: &Path, name: &str) -> Option<PathBuf> {
    Record::load(root)
        .ok()
        .and_then(|mut record| record.tools.remove(name))
        .filter(|path| path.is_absolute())
        .and_then(|path| which::which(path).ok())
        .or_else(|| which::which(name).ok())
}

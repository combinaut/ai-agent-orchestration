use super::super::Layout;
use super::{Error, PathBuf, Record, digest};
pub(super) fn direct_binary(l: &Layout) -> Result<Option<PathBuf>, Error> {
    let bin = l.home.join(".local/bin/orch");
    if !bin.is_symlink() && bin.is_file() && bin.canonicalize()? == l.executable.canonicalize()? {
        return Ok(Some(bin.canonicalize()?));
    }
    Ok(None)
}

pub(in crate::external::setup) fn binary_current(l: &Layout) -> Result<bool, Error> {
    let Some(bin) = direct_binary(l)? else {
        return Ok(true);
    };
    Ok(Record::load(&l.orch)?.files.get(&bin) == Some(&digest(&bin)?))
}

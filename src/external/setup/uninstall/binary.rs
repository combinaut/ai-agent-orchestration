use super::super::Layout;
use super::{Error, Facts, PathBuf, Record, digest, kit_plugins};
pub(super) fn direct_binary(l: &Layout) -> Result<Option<PathBuf>, Error> {
    let bin = l.home.join(".local/bin/orch");
    if !bin.is_symlink() && bin.is_file() && bin.canonicalize()? == l.executable.canonicalize()? {
        return Ok(Some(bin.canonicalize()?));
    }
    Ok(None)
}

pub(in crate::external::setup) fn record_current(f: &Facts) -> Result<bool, Error> {
    let l = &f.layout;
    let record = Record::load(&l.orch)?;
    if f.settings.herdr
        && !f.links_only
        && kit_plugins(f).any(|(id, path)| record.plugins.get(&id) != Some(&path))
    {
        return Ok(false);
    }
    let Some(bin) = direct_binary(l)? else {
        return Ok(true);
    };
    Ok(record.files.get(&bin) == Some(&digest(&bin)?))
}

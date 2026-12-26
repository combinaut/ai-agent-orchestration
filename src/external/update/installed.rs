use super::{Release, locks};
use std::io;

pub(super) fn pending() -> io::Result<Option<Release>> {
    let current = Release::from_version(crate::domain::update::CURRENT);
    let state = locks::folder()?;
    let record = crate::external::publish::optional(&state.join("update.refresh"))?;
    Ok((record == current.tag_name).then_some(current))
}

pub(super) fn checks() -> io::Result<Vec<crate::domain::doctor::Check>> {
    let state = locks::folder()?;
    let root = state
        .parent()
        .ok_or_else(|| io::Error::other("Missing kit root"))?;
    if !crate::external::setup::installed(root) {
        return Ok(Vec::new());
    }
    Ok(crate::external::doctor::kit_checks())
}

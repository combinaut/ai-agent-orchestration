use super::{PathBuf, Paths, Result, roster};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
fn root(paths: &Paths) -> PathBuf {
    paths
        .claude
        .root()
        .join("coordinator/worker-signals/subagent-wakes")
}
fn name(pane: &str) -> String {
    hex::encode(Sha256::digest(pane.as_bytes()))
}
pub(super) fn receipt(paths: &Paths, pane: &str) -> PathBuf {
    root(paths).join(format!("{}.json", name(pane)))
}
pub(super) fn prune(paths: &Paths, roster: &roster::Roster) -> Result<()> {
    if !roster.owners_known {
        return Ok(());
    }
    let live = roster
        .rows
        .iter()
        .map(|r| name(&r.pane))
        .collect::<BTreeSet<_>>();
    for path in super::super::files(&root(paths))? {
        let Some(stem) = path.file_stem().and_then(|v| v.to_str()) else {
            continue;
        };
        if stem.len() != 64 || !stem.bytes().all(|b| b.is_ascii_hexdigit()) || live.contains(stem) {
            continue;
        }
        if matches!(
            path.extension().and_then(|v| v.to_str()),
            Some("json" | "warning")
        ) {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

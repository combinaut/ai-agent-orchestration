use super::{Error, Path, Result, Values, exports, read, settings};
use crate::external::setup::child;
use std::{fmt::Write, path::PathBuf};
const LOCAL: &str = ".orchestration.local.toml";

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = child::run("git", |c| c.arg("-C").arg(dir).args(args.iter().copied()))
        .map_err(|e| Error(e.to_string()))?;
    if !out.status.success() {
        return Err(Error(String::from_utf8_lossy(&out.stderr).trim().into()));
    }
    String::from_utf8(out.stdout)
        .map(|s| s.trim_end().into())
        .map_err(|e| Error(e.to_string()))
}
fn layer(dir: &Path, personal: bool, layers: &mut Vec<(String, Values)>) -> Result<()> {
    let path = dir.join(if personal {
        LOCAL
    } else {
        ".orchestration.toml"
    });
    let label = path.display().to_string();
    if !path
        .try_exists()
        .map_err(|e| Error(format!("{label}: {e}")))?
    {
        return Ok(());
    }
    if personal && (path.is_symlink() || !git(dir, &["ls-files", "--", LOCAL])?.is_empty()) {
        return Err(Error(format!(
            "{label}: personal settings must be an untracked regular file"
        )));
    }
    let values = settings::repo(&label, &read(&path)?, personal)?;
    layers.push((label, values));
    Ok(())
}
pub(crate) fn layers(dir: &Path) -> Result<Vec<(String, Values)>> {
    let dir = dir
        .canonicalize()
        .map_err(|e| Error(format!("{}: {e}", dir.display())))?;
    let mut files = vec![];
    let Some(root) = dir.ancestors().find(|d| d.join(".git").exists()) else {
        return Ok(files);
    };
    layer(root, false, &mut files)?;
    let common = PathBuf::from(git(
        root,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?);
    if let Some(main) = common
        .parent()
        .filter(|p| *p != root && common.ends_with(".git"))
    {
        layer(main, true, &mut files)?;
    }
    layer(root, true, &mut files)?;
    Ok(files)
}
pub(crate) fn repository(dir: &Path, warnings: &mut Vec<String>) -> Result<String> {
    let values = settings::resolved_repo(layers(dir)?, &exports(), warnings);
    let mut lines = String::new();
    for (key, value) in values {
        if value.contains(['\r', '\n']) {
            return Err(Error(format!("{key}: must stay on one line")));
        }
        let _ = writeln!(lines, "{key}={value}");
    }
    Ok(lines)
}

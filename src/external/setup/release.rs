use crate::domain::update::CURRENT;
use std::{fs, io, path::Path};
fn release_path(target: &Path, root: &Path) -> Option<String> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    let target = target.canonicalize().unwrap_or_else(|_| target.to_owned());
    target
        .strip_prefix(root.join("releases"))
        .ok()?
        .components()
        .next()?
        .as_os_str()
        .to_str()
        .map(str::to_owned)
}

fn checkout_version(repo: &Path) -> Option<semver::Version> {
    let text = fs::read_to_string(repo.join("Cargo.toml")).ok()?;
    let doc: toml::Table = toml::from_str(&text).ok()?;
    semver::Version::parse(doc.get("package")?.get("version")?.as_str()?).ok()
}

#[test]
fn release_link_identifies_old_install_without_pending_record() {
    let root = Path::new("/kit");
    let target = root.join("releases/1.0.0/skills/sample");
    assert_eq!(release_path(&target, root).as_deref(), Some("1.0.0"));
}

#[test]
fn release_link_resolves_aliased_root() {
    let tmp = tempfile::tempdir().unwrap();
    let alias = tmp.path().join("alias");
    std::os::unix::fs::symlink(tmp.path(), &alias).unwrap();
    let target = tmp.path().join("releases/1.0.0/skills/sample");
    fs::create_dir_all(&target).unwrap();
    assert_eq!(release_path(&target, &alias).as_deref(), Some("1.0.0"));
}

pub(super) fn stale_release(manifest: &Path, root: &Path, repo: &Path) -> io::Result<bool> {
    let installed = fs::read_to_string(manifest)?;
    let mut checked = false;
    for link in installed.lines() {
        let Ok(target) = fs::read_link(link) else {
            continue;
        };
        let target = Path::new(link)
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(target);
        let Some(version) = release_path(&target, root) else {
            continue;
        };
        checked = true;
        if version != CURRENT {
            return Ok(true);
        }
    }
    if !checked {
        let version = semver::Version::parse(CURRENT).map_err(io::Error::other)?;
        if checkout_version(repo).is_some_and(|installed| installed < version) {
            return Ok(true);
        }
    }
    Ok(false)
}

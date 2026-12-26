use super::{Release, locks};
use std::{fs, io, path::Path};

pub(super) fn pending() -> io::Result<Option<Release>> {
    let current = Release::from_version(crate::domain::update::CURRENT);
    let state = locks::folder()?;
    let record = crate::external::publish::optional(&state.join("update.refresh"))?;
    Ok((record == current.tag_name).then_some(current))
}

pub(super) fn refresh() -> io::Result<Option<Release>> {
    let current = Release::from_version(crate::domain::update::CURRENT);
    let state = locks::folder()?;
    let root = state
        .parent()
        .ok_or_else(|| io::Error::other("Missing kit root"))?;
    let manifest = root.join("setup/links");
    if !manifest.is_file() {
        return Ok(None);
    }
    let repo = crate::external::setup::repo_path().map_err(io::Error::other)?;
    let installed = fs::read_to_string(manifest)?;
    let mut checked = false;
    for link in installed.lines() {
        let Ok(target) = fs::read_link(link) else {
            continue;
        };
        let Some(version) = release_path(&target, root) else {
            continue;
        };
        checked = true;
        if version != current.version() {
            return Ok(Some(current));
        }
    }
    if !checked {
        let version = semver::Version::parse(current.version()).map_err(io::Error::other)?;
        if checkout_version(&repo).is_some_and(|installed| installed < version) {
            return Ok(Some(current));
        }
    }
    let values = crate::external::settings::resolved().map_err(io::Error::other)?;
    let needs_refresh =
        crate::external::setup::hooks_need_refresh(&values).map_err(io::Error::other)?;
    Ok(needs_refresh.then_some(current))
}

fn release_path<'a>(target: &'a Path, root: &Path) -> Option<&'a str> {
    target
        .strip_prefix(root.join("releases"))
        .ok()?
        .components()
        .next()?
        .as_os_str()
        .to_str()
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
    assert_eq!(release_path(&target, root), Some("1.0.0"));
}

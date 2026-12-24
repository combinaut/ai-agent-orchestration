use super::{BTreeSet, Error, Layout, Path, PathBuf, Settings, git, list, machine, read, relocate};
use crate::domain::setup::config::convert;

pub(super) fn collect(layout: &Layout, settings: &mut Settings) -> Result<(), Error> {
    let mut clones = machine::clones(layout)?;
    let home = layout.home.to_string_lossy();
    let mapped = settings.placeholders.get("ORCH_LEGACY_MAP_REPO");
    clones.extend(
        settings
            .watched
            .iter()
            .chain(mapped)
            .map(|s| PathBuf::from(s.replace("${HOME}", &home).replace("$HOME", &home))),
    );
    let mut paths = BTreeSet::new();
    for repo in clones
        .iter()
        .filter(|p| p.is_absolute() && p.join(".git").exists())
    {
        paths.insert(repo.join(".orchestration.local.toml"));
        if let Some(root) = main_checkout(repo)? {
            paths.insert(root.join(".orchestration.local.toml"));
        }
    }
    for path in paths {
        inspect(settings, &path, &path)?;
    }
    snippets(layout, settings)
}

fn main_checkout(repo: &Path) -> Result<Option<PathBuf>, Error> {
    if !repo.join(".git").is_file() {
        return Ok(None);
    }
    let common = match git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    ) {
        Ok(value) => value,
        Err(Error::Probe(_)) => return Ok(None),
        Err(error) => return Err(error),
    };
    let root = Path::new(common.trim())
        .parent()
        .ok_or_else(|| Error::Refused("Invalid Git directory".into()))?;
    Ok(Some(root.to_owned()))
}

fn snippets(layout: &Layout, settings: &mut Settings) -> Result<(), Error> {
    let dest = layout.orch.join("repo-snippets");
    let source = relocate::input(
        &layout.claude().join("orchestration-repo-snippets"),
        &dest,
        &layout.orch,
    )?;
    for folder in list(&source)?
        .into_iter()
        .filter(|p| p.is_dir() && !p.is_symlink())
    {
        let files = list(&folder)?;
        files
            .iter()
            .filter(|p| p.extension().is_some_and(|s| s == "toml"))
            .try_for_each(|file| {
                let relative = file
                    .strip_prefix(&source)
                    .map_err(|e| Error::Probe(e.to_string()))?;
                inspect(settings, file, &dest.join(relative))
            })?;
    }
    Ok(())
}

fn inspect(settings: &mut Settings, source: &Path, dest: &Path) -> Result<(), Error> {
    if !source.is_file() {
        return Ok(());
    }
    let Some(change) = convert(source, &read(source)?)? else {
        return Ok(());
    };
    if source.is_symlink() {
        return Err(Error::Refused(format!("{} is a symlink", source.display())));
    }
    if source.ends_with(".orchestration.local.toml") {
        let root = source
            .parent()
            .ok_or_else(|| Error::Refused("missing clone".into()))?;
        if !git(root, &["ls-files", "--", ".orchestration.local.toml"])?.is_empty() {
            return Err(Error::Refused(format!(
                "{} is tracked by git",
                source.display()
            )));
        }
    }
    settings.conversions.insert(dest.into(), change);
    Ok(())
}

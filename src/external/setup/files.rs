use std::os::unix::fs::MetadataExt;

use super::{
    BTreeMap, BTreeSet, Entry, Error, Integration, Inventory, Layout, Path, PathBuf, Settings,
    Units, fs, io, list, read, targets,
};

mod instructions;
mod inventory;

pub(super) use instructions::{rule_entries, rules};
pub(super) use inventory::inventory;

type Entries = BTreeMap<PathBuf, Entry>;

pub(super) fn manifest(path: &Path) -> Result<Option<BTreeSet<PathBuf>>, Error> {
    path.is_file()
        .then(|| read(path).map(|text| text.lines().map(PathBuf::from).collect()))
        .transpose()
}

fn resolve(path: &Path) -> Result<Option<PathBuf>, Error> {
    match path.canonicalize() {
        Ok(target) => Ok(Some(target)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::Read(path.into(), error)),
    }
}

fn entry(path: &Path, text: bool) -> Result<Option<Entry>, Error> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Read(path.into(), e)),
    };
    if meta.is_symlink() && fs::read_link(path)? == path {
        return Ok(None);
    }
    let content = if text && path.is_file() {
        Some(read(path)?)
    } else {
        None
    };
    let entry = if meta.is_symlink() {
        Entry::Link {
            target: fs::read_link(path)?,
            resolved: resolve(path)?,
            content,
        }
    } else if meta.is_dir() {
        Entry::Directory
    } else {
        Entry::File(content.unwrap_or_default())
    };
    Ok(Some(entry))
}

pub(super) fn entries(paths: BTreeSet<PathBuf>, text: bool) -> Result<Entries, Error> {
    paths
        .into_iter()
        .filter_map(|path| {
            entry(&path, text)
                .transpose()
                .map(|result| result.map(|item| (path, item)))
        })
        .collect()
}

fn same(a: &Path, b: &Path) -> bool {
    if a == b || fs::read_link(a).is_ok_and(|p| a.parent().unwrap_or(a).join(p) == b) {
        return true;
    }
    match (a.metadata(), b.metadata()) {
        (Ok(x), Ok(y)) => x.ino() == y.ino() && x.dev() == y.dev(),
        _ => false,
    }
}

pub(super) fn shared_skills_alias(layout: &Layout) -> bool {
    let shared = layout.home.join(".agents/skills");
    same(&shared, &layout.claude().join("skills")) || same(&shared, &layout.repo.join("skills"))
}

pub(super) fn links(
    layout: &Layout,
    inventory: &Inventory,
    manifest: Option<&BTreeSet<PathBuf>>,
) -> Result<Entries, Error> {
    let claude = layout.claude();
    let mut paths = targets(layout, inventory)
        .into_keys()
        .collect::<BTreeSet<_>>();
    paths.extend(manifest.into_iter().flatten().cloned());
    paths.extend(
        inventory
            .skills
            .iter()
            .map(|s| claude.join(format!("commands/{s}.md"))),
    );
    paths.extend(list(&claude.join("skills"))?);
    paths.insert(claude.clone());
    paths.insert(layout.manifest());
    paths.extend(layout.runtime_dirs());
    let parents = paths
        .iter()
        .flat_map(|p| {
            p.ancestors()
                .skip(1)
                .take_while(|p| *p != claude && p.starts_with(&claude))
                .map(Path::to_owned)
        })
        .collect::<Vec<_>>();
    paths.extend(parents);
    let mut result = entries(paths, false)?;
    let reports = claude.join("worker-reports");
    if !reports.try_exists()? && !reports.is_symlink() {
        let rules = layout.orch.join("reports/machine-rules.md");
        if let Some(existing) = entry(&rules, false)? {
            result.insert(reports.join("machine-rules.md"), existing);
        }
    }
    Ok(result)
}

pub(super) fn hook_entries(layout: &Layout) -> Result<Entries, Error> {
    entries(
        BTreeSet::from([layout.claude_settings(), layout.codex.join("hooks.json")]),
        true,
    )
}

pub(super) fn personal_entries(
    layout: &Layout,
    settings: &Settings,
    units: &Units,
    integration: &Integration,
) -> Result<Entries, Error> {
    let claude = layout.claude();
    let mut paths = BTreeSet::new();
    paths.extend(units.services.keys().cloned());
    paths.extend(units.templates.keys().cloned());
    paths.insert(claude.join("coordinator/watchers/.registered-revision"));
    if let Some(profile) = &integration.chrome {
        paths.insert(profile.join("NativeMessagingHosts/orch.pr_tabs.json"));
        paths.insert(layout.orch.join("state/pr-tabs/pr-tabs-host"));
    }
    let mut result = hook_entries(layout)?;
    result.extend(entries(paths, true)?);
    let mut metadata =
        BTreeSet::from([settings.path.clone(), layout.home.join(".local/bin/herdr")]);
    metadata.extend(settings.snippet_paths(&layout.orch));
    metadata.extend(integration.font.iter().cloned());
    if settings.migration.is_some() {
        metadata.extend(list(&claude)?.into_iter().filter(|p| {
            p.file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("orchestration.env.bak"))
        }));
    }
    result.extend(entries(metadata, false)?);
    Ok(result)
}

#[test]
fn shared_skills_directory_can_point_into_clone() {
    let home = tempfile::tempdir().unwrap();
    let layout = Layout {
        home: home.path().into(),
        repo: home.path().join("kit"),
        ..Layout::default()
    };
    let skills = layout.repo.join("skills");
    fs::create_dir_all(layout.home.join(".agents")).unwrap();
    std::os::unix::fs::symlink(&skills, layout.home.join(".agents/skills")).unwrap();
    assert!(shared_skills_alias(&layout));
    fs::create_dir_all(skills.join("review-prs")).unwrap();
    assert!(shared_skills_alias(&layout));
}

use super::{
    BTreeMap, BTreeSet, Destination, Entry, Error, Instructions, Integration, Inventory, Layout,
    Path, PathBuf, Settings, Source, Units, fs, git, io, list, read, targets,
};
use std::os::unix::fs::MetadataExt;

type Entries = BTreeMap<PathBuf, Entry>;

pub(super) fn manifest(claude: &Path) -> Result<Option<BTreeSet<PathBuf>>, Error> {
    let path = claude.join(".orch-links");
    path.is_file()
        .then(|| read(&path).map(|text| text.lines().map(PathBuf::from).collect()))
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

fn entries(paths: BTreeSet<PathBuf>, text: bool) -> Result<Entries, Error> {
    paths
        .into_iter()
        .filter_map(|path| {
            entry(&path, text)
                .transpose()
                .map(|result| result.map(|item| (path, item)))
        })
        .collect()
}

fn destination(kind: &str) -> Option<Destination> {
    match kind {
        "claude" => Some(Destination::Claude),
        "bin" => Some(Destination::Bin),
        _ => kind
            .strip_prefix("agy/")
            .map(|name| Destination::Agy(name.into())),
    }
}

fn listing(source: &Source, specs: &[&str]) -> Result<BTreeMap<PathBuf, bool>, Error> {
    let empty = git(&source.root, &["hash-object", "-t", "tree", "--stdin"])?;
    let mut args = vec![
        "diff",
        "--raw",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        empty.trim(),
        source.revision,
        "--",
        ":(glob)**",
    ];
    args.extend_from_slice(specs);
    let output = git(&source.root, &args)?;
    let mut fields = output.split_terminator('\0');
    let mut files = BTreeMap::new();
    while let Some(info) = fields.next() {
        let path = fields
            .next()
            .ok_or_else(|| Error::Probe("git diff: missing path".into()))?;
        let regular = info
            .split_whitespace()
            .nth(1)
            .is_some_and(|mode| mode.starts_with("100"));
        files.insert(path.into(), regular);
    }
    Ok(files)
}

fn skill(path: &Path) -> Option<String> {
    let relative = path.strip_prefix("skills").ok()?;
    let (name, _) = relative.to_str()?.split_once('/')?;
    (!name.starts_with('.')).then(|| name.to_owned())
}

pub(super) fn inventory(source: &Source) -> Result<Inventory, Error> {
    let manifest = source.text(Path::new("install-paths"))?;
    let entries = manifest.lines().filter_map(|line| line.split_once(' '));
    let specs: Vec<_> = entries
        .clone()
        .filter_map(|(kind, path)| (kind == "coordinator").then_some(path))
        .collect();
    if !specs.contains(&"coordinator/") {
        return Err(Error::Probe(
            "install-paths: missing coordinator/ pathspec".into(),
        ));
    }
    let listing = listing(source, &specs)?;
    let explicit =
        entries.filter_map(|(kind, path)| Some((destination(kind)?, PathBuf::from(path))));
    let selected = listing
        .iter()
        .filter(|(p, regular)| **regular && (p.starts_with("coordinator") || is_rule(p)))
        .map(|(path, _)| (Destination::Claude, path.clone()));
    let sources = explicit.chain(selected).collect();
    let skills = listing
        .keys()
        .filter_map(|p| skill(p))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let tracked = listing
        .keys()
        .flat_map(|p| p.ancestors().map(Path::to_owned))
        .collect();
    Ok(Inventory {
        sources,
        skills,
        tracked,
    })
}

fn is_rule(path: &Path) -> bool {
    path.parent() == Some(Path::new("rules")) && path.extension().is_some_and(|ext| ext == "md")
}

fn markdown(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    Ok(list(dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect())
}

pub(super) fn shared_skills_alias(layout: &Layout) -> bool {
    same(
        &layout.home.join(".agents/skills"),
        &layout.claude().join("skills"),
    )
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

pub(super) fn rules(
    layout: &Layout,
    source: &Source,
    inventory: &Inventory,
) -> Result<Instructions, Error> {
    let claude = layout.claude().join("CLAUDE.md");
    let codex = layout.codex.join("AGENTS.md");
    let personal = markdown(&layout.claude().join("rules"))?;
    let mut unsafe_rules = BTreeSet::new();
    if same(&codex, &claude)
        || personal.iter().any(|p| same(&codex, p))
        || (codex.is_symlink() && !codex.try_exists()?)
    {
        unsafe_rules.insert(codex);
    }
    if claude.is_symlink() && !claude.try_exists()? && !missing_target(&claude) {
        unsafe_rules.insert(claude);
    }
    let mut rules = BTreeMap::new();
    for path in personal {
        if path.is_file() && !retired_rule(&path, layout, source, inventory) {
            rules.insert(path.clone(), read(&path)?);
        }
    }
    for (_, path) in inventory.sources.iter().filter(|(_, p)| is_rule(p)) {
        rules.insert(layout.claude().join(path), source.text(path)?);
    }
    let snippet = source.text(Path::new("snippets/CLAUDE.md.snippet"))?;
    Ok(Instructions {
        snippet,
        unsafe_rules,
        rules,
    })
}

fn retired_rule(path: &Path, layout: &Layout, source: &Source, inventory: &Inventory) -> bool {
    source.revision != "HEAD"
        && fs::read_link(path).is_ok_and(|target| inventory.removed(&layout.repo, &target))
}

fn missing_target(path: &Path) -> bool {
    let Ok(target) = fs::read_link(path) else {
        return false;
    };
    let dest = path.parent().unwrap_or(path).join(target);
    dest.symlink_metadata()
        .is_err_and(|err| err.kind() == io::ErrorKind::NotFound)
        && dest.parent().is_some_and(Path::is_dir)
}

pub(super) fn rule_entries(layout: &Layout) -> Result<Entries, Error> {
    let paths = [
        layout.claude().join("CLAUDE.md"),
        layout.codex.join("AGENTS.md"),
        layout.plugin().join("hooks.json"),
    ];
    let agy = markdown(&layout.plugin().join("rules"))?
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("claude-"))
        });
    entries(paths.into_iter().chain(agy).collect(), true)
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
    paths.insert(claude.join(".orch-links"));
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
    entries(paths, false)
}

pub(super) fn personal_entries(
    layout: &Layout,
    settings: &Settings,
    units: &Units,
    integration: &Integration,
) -> Result<Entries, Error> {
    let claude = layout.claude();
    let mut paths = BTreeSet::from([claude.join("settings.json")]);
    paths.extend(units.services.keys().cloned());
    paths.extend(units.templates.keys().cloned());
    if settings.services {
        paths.insert(claude.join("coordinator/watchers/.registered-revision"));
    }
    if let Some(profile) = &integration.chrome {
        paths.insert(profile.join("NativeMessagingHosts/orch.pr_tabs.json"));
        paths.insert(claude.join("chrome-pr-tabs/pr-tabs-host"));
    }
    let mut result = entries(paths, true)?;
    let mut metadata =
        BTreeSet::from([settings.path.clone(), layout.home.join(".local/bin/herdr")]);
    metadata.extend(settings.snippet_paths(&claude));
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

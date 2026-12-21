use super::super::{BTreeMap, BTreeSet, Destination, Error, Inventory, Path, PathBuf, Source, git};

fn destination(kind: &str) -> Option<Destination> {
    match kind {
        "claude" => Some(Destination::Claude),
        "bin" => Some(Destination::Bin),
        _ => kind
            .strip_prefix("agy/")
            .map(|name| Destination::Agy(name.into())),
    }
}

fn relative(path: &Path) -> Result<(), Error> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(Error::Refused(format!(
            "invalid install path {}",
            path.display()
        )));
    }
    Ok(())
}

fn validate(source: &(Destination, PathBuf)) -> Result<(), Error> {
    if let Destination::Agy(name) = &source.0 {
        relative(name)?;
    }
    relative(&source.1)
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

fn coordinator(manifest: &str) -> Result<Vec<&str>, Error> {
    let specs: Vec<_> = manifest
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(kind, path)| (kind == "coordinator").then_some(path))
        .collect();
    if !specs.contains(&"coordinator/") {
        return Err(Error::Probe(
            "install-paths: missing coordinator/ pathspec".into(),
        ));
    }
    Ok(specs)
}

pub(in crate::external::setup) fn inventory(source: &Source) -> Result<Inventory, Error> {
    let manifest = source.text(Path::new("install-paths"))?;
    let entries = manifest.lines().filter_map(|line| line.split_once(' '));
    let specs = coordinator(&manifest)?;
    let listing = listing(source, &specs)?;
    let explicit =
        entries.filter_map(|(kind, path)| Some((destination(kind)?, PathBuf::from(path))));
    let selected = listing
        .iter()
        .filter(|(p, regular)| **regular && (p.starts_with("coordinator") || is_rule(p)))
        .map(|(path, _)| (Destination::Claude, path.clone()));
    let sources: Vec<_> = explicit.chain(selected).collect();
    sources.iter().try_for_each(validate)?;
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

pub(super) fn is_rule(path: &Path) -> bool {
    path.parent() == Some(Path::new("rules")) && path.extension().is_some_and(|ext| ext == "md")
}

#[cfg(test)]
#[test]
fn paths_stay_below_install_roots() {
    for path in ["", "/tmp/file", "../other", "dir/../../other"] {
        assert!(relative(Path::new(path)).is_err());
    }
    assert!(relative(Path::new("hooks/guard-bash.py")).is_ok());
}

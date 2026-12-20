use super::Checkout;
use std::{collections::BTreeSet, os::unix::fs::MetadataExt};

use super::{Destination, Entry, Error, Facts, Path, PathBuf, fs, git, io, list, read, targets};

pub(super) fn record(f: &mut Facts, path: &Path, text: bool) -> Result<(), Error> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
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
            resolved: path.canonicalize().ok(),
            content,
        }
    } else if meta.is_dir() {
        Entry::Directory
    } else {
        Entry::File(content.unwrap_or_default())
    };
    f.entries.insert(path.to_owned(), entry);
    Ok(())
}

pub(super) fn source(f: &Facts, root: &Path, path: &Path) -> Result<String, Error> {
    if f.checkout == Checkout::Behind {
        git(root, &["show", &format!("@{{u}}:{}", path.display())])
    } else {
        read(&root.join(path))
    }
}

fn tracked(f: &Facts, root: &Path, specs: &[&str]) -> Result<BTreeSet<PathBuf>, Error> {
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend_from_slice(specs);
    let mut files = git(root, &args)?
        .split_terminator('\0')
        .map(PathBuf::from)
        .filter(|path| {
            root.join(path)
                .symlink_metadata()
                .is_ok_and(|m| m.is_file())
        })
        .collect::<BTreeSet<_>>();
    if f.checkout == Checkout::Behind {
        update_tracked(root, specs, &mut files)?;
    }
    Ok(files)
}

fn update_tracked(root: &Path, specs: &[&str], files: &mut BTreeSet<PathBuf>) -> Result<(), Error> {
    let mut diff = vec![
        "diff",
        "--raw",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        "HEAD",
        "@{u}",
        "--",
    ];
    diff.extend_from_slice(specs);
    let changes = git(root, &diff)?;
    let mut fields = changes.split_terminator('\0');
    while let Some(info) = fields.next() {
        let path = fields
            .next()
            .ok_or_else(|| Error::Refused("missing path in upstream diff".into()))?;
        if info
            .split_whitespace()
            .nth(1)
            .is_some_and(|mode| mode.starts_with("100"))
        {
            files.insert(path.into());
        } else {
            files.remove(Path::new(path));
        }
    }
    Ok(())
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

fn skills(f: &Facts, root: &Path) -> Result<Vec<String>, Error> {
    if f.checkout == Checkout::Behind {
        return Ok(
            git(root, &["ls-tree", "-z", "-d", "--name-only", "@{u}:skills"])?
                .split_terminator('\0')
                .map(String::from)
                .collect(),
        );
    }
    Ok(list(&root.join("skills"))?
        .into_iter()
        .filter(|p| p.is_dir())
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect())
}

fn inventory(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let manifest = source(f, root, Path::new("install-paths"))?;
    let entries = manifest.lines().filter_map(|line| line.split_once(' '));
    let specs: Vec<_> = entries
        .clone()
        .filter_map(|(kind, path)| (kind == "coordinator").then_some(path))
        .collect();
    if specs.is_empty() {
        return Err(Error::Refused("missing coordinator pathspec".into()));
    }
    f.sources = entries
        .filter_map(|(kind, path)| Some((destination(kind)?, path.into())))
        .collect();
    f.sources.extend(
        tracked(f, root, &specs)?
            .into_iter()
            .map(|path| (Destination::Claude, path)),
    );
    f.skills = skills(f, root)?;
    Ok(())
}

fn markdown(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    Ok(list(dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect())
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

pub(super) fn rules(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let dir = f.claude().join("rules");
    let claude = f.claude().join("CLAUDE.md");
    let codex = f.codex.join("AGENTS.md");
    if same(&codex, &claude) {
        f.unsafe_rules.insert(codex.clone());
    }
    for p in markdown(&dir)? {
        if same(&codex, &p) {
            f.unsafe_rules.insert(codex.clone());
        }
        if p.is_file() {
            f.rules.insert(p.clone(), read(&p)?);
        }
    }
    let tracked_rules = tracked(f, root, &[":(glob)rules/*.md"])?;
    let contents = tracked_rules
        .iter()
        .map(|rel| {
            let text = source(f, root, rel)?;
            Ok((f.claude().join(rel), text))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    f.rules.extend(contents);
    f.sources.extend(
        tracked_rules
            .into_iter()
            .map(|rel| (Destination::Claude, rel)),
    );
    record_rule_files(f, root, [claude, codex])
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

fn record_rule_files(f: &mut Facts, root: &Path, paths: [PathBuf; 2]) -> Result<(), Error> {
    for p in paths {
        if p.is_symlink()
            && p.canonicalize().is_err()
            && (p == f.codex.join("AGENTS.md") || !missing_target(&p))
        {
            f.unsafe_rules.insert(p.clone());
        }
        record(f, &p, true)?;
    }
    f.snippet = source(f, root, Path::new("snippets/CLAUDE.md.snippet"))?;
    for p in markdown(&f.plugin().join("rules"))? {
        if p.file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("claude-"))
        {
            record(f, &p, true)?;
        }
    }
    record(f, &f.plugin().join("hooks.json"), true)
}

fn record_path(f: &mut Facts, path: &Path) -> Result<(), Error> {
    let claude = f.claude();
    for p in path.ancestors().take_while(|a| *a != claude) {
        if !f.entries.contains_key(p) {
            record(f, p, false)?;
        }
        if !p.starts_with(&claude) {
            break;
        }
    }
    Ok(())
}

fn record_links(f: &mut Facts) -> Result<(), Error> {
    let claude = f.claude();
    f.shared_skills_alias = same(&f.home.join(".agents/skills"), &claude.join("skills"));
    let mut paths = targets(f).into_keys().collect::<Vec<_>>();
    paths.extend(f.manifest.iter().flatten().cloned());
    paths.extend(
        f.skills
            .iter()
            .map(|s| claude.join(format!("commands/{s}.md"))),
    );
    paths.extend(list(&claude.join("skills"))?);
    paths.extend(f.runtime_dirs());
    for path in paths {
        record_path(f, &path)?;
    }
    Ok(())
}

fn mark_deleted(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let gone = git(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=D",
            "-z",
            "HEAD",
            "@{u}",
        ],
    )?;
    let deleted = gone
        .split_terminator('\0')
        .map(|name| f.repo.join(name))
        .collect::<BTreeSet<_>>();
    for p in f.manifest.iter().flatten() {
        if let Some(Entry::Link {
            target, resolved, ..
        }) = f.entries.get_mut(p)
            && deleted.contains(target)
        {
            *resolved = None;
            f.rules.remove(p);
        }
    }
    Ok(())
}

fn record_settings(f: &mut Facts) -> Result<(), Error> {
    let claude = f.claude();
    record(f, &claude.join("settings.json"), true)?;
    if f.settings.migration.is_none() {
        return Ok(());
    }
    for p in list(&claude)? {
        if p.file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("orchestration.env.bak"))
        {
            record(f, &p, false)?;
        }
    }
    Ok(())
}

pub(super) fn collect(f: &mut Facts, root: &Path) -> Result<(), Error> {
    inventory(f, root)?;
    rules(f, root)?;
    record_links(f)?;
    if f.checkout == Checkout::Behind {
        mark_deleted(f, root)?;
    }
    if !f.links_only {
        record_settings(f)?;
    }
    Ok(())
}

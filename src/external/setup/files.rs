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
    }
    Ok(files)
}

fn inventory(f: &mut Facts, root: &Path) -> Result<(), Error> {
    let manifest = source(f, root, Path::new("install-paths"))?;
    let mut args = vec![];
    for line in manifest.lines() {
        let Some((kind, path)) = line.split_once(' ') else {
            continue;
        };
        let dest = match kind {
            "coordinator" => {
                args.push(path);
                continue;
            }
            "claude" => Destination::Claude,
            "bin" => Destination::Bin,
            _ if kind.starts_with("agy/") => Destination::Agy(kind[4..].into()),
            _ => continue,
        };
        f.sources.push((dest, path.into()));
    }
    if args.is_empty() {
        return Err(Error::Refused("missing coordinator pathspec".into()));
    }
    for path in tracked(f, root, &args)? {
        f.sources.push((Destination::Claude, path));
    }
    if f.checkout == Checkout::Behind {
        f.skills = git(root, &["ls-tree", "-z", "-d", "--name-only", "@{u}:skills"])?
            .split_terminator('\0')
            .map(String::from)
            .collect();
    } else {
        for path in list(&root.join("skills"))? {
            if path.is_dir()
                && let Some(name) = path.file_name()
            {
                f.skills.push(name.to_string_lossy().into_owned());
            }
        }
    }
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
fn rules(f: &mut Facts, root: &Path) -> Result<(), Error> {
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
    for rel in tracked(f, root, &[":(glob)rules/*.md"])? {
        let text = source(f, root, &rel)?;
        f.rules.insert(f.claude().join(&rel), text);
        f.sources.push((Destination::Claude, rel));
    }
    for p in [claude, codex] {
        if p.is_symlink() && p.canonicalize().is_err() {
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
pub(super) fn collect(f: &mut Facts, root: &Path) -> Result<(), Error> {
    inventory(f, root)?;
    rules(f, root)?;
    let claude = f.claude();
    let mut paths = targets(f).into_keys().collect::<Vec<_>>();
    paths.extend(f.manifest.iter().flatten().cloned());
    paths.extend(
        f.skills
            .iter()
            .map(|s| claude.join(format!("commands/{s}.md"))),
    );
    paths.extend(list(&claude.join("skills"))?);
    paths.extend(
        [
            "heavy-slots",
            "context-usage",
            "coordinator/watchers/bindings",
            "coordinator/watchers/prod-context",
        ]
        .map(|s| claude.join(s)),
    );
    for path in paths {
        for p in path.ancestors().take_while(|a| *a != claude) {
            if !f.entries.contains_key(p) {
                record(f, p, false)?;
            }
            if !p.starts_with(&claude) {
                break;
            }
        }
    }
    if f.checkout == Checkout::Behind {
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
    }
    if !f.links_only {
        record(f, &claude.join("settings.json"), true)?;
        if f.settings.migration.is_some() {
            for p in list(&claude)?.into_iter().filter(|p| {
                p.file_name()
                    .is_some_and(|s| s.to_string_lossy().starts_with("orchestration.env.bak"))
            }) {
                record(f, &p, false)?;
            }
        }
    }
    Ok(())
}

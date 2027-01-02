use std::io;

use super::super::{
    BTreeMap, BTreeSet, Error, Instructions, Inventory, Layout, Path, PathBuf, Source, fs, list,
    read,
};
use super::{Entries, entries, inventory::is_rule, same};

fn markdown(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    Ok(list(dir)?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect())
}

pub(in crate::external::setup) fn rules(
    layout: &Layout,
    source: &Source,
    inventory: &Inventory,
) -> Result<Instructions, Error> {
    let claude = layout.claude().join("CLAUDE.md");
    let codex = layout.codex.join("AGENTS.md");
    let personal = markdown(&layout.claude().join("rules"))?;
    let mut unsafe_rules = BTreeSet::new();
    let shared_claude = same(&codex, &claude);
    let shared_personal = personal.iter().any(|p| same(&codex, p));
    if shared_claude || shared_personal || (codex.is_symlink() && !resolves(&codex)?) {
        unsafe_rules.insert(codex);
    }
    if claude.is_symlink() && !resolves(&claude)? && !missing_target(&claude) {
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
    let snippet = phone_rules(snippet);
    Ok(Instructions {
        snippet,
        unsafe_rules,
        shared_claude,
        shared_personal,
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

pub(in crate::external::setup) fn rule_entries(layout: &Layout) -> Result<Entries, Error> {
    let paths = [
        layout.claude().join("CLAUDE.md"),
        layout.codex.join("AGENTS.md"),
        layout.codex.join("AGENTS.override.md"),
        layout.plugin().join("hooks.json"),
    ];
    let agy = markdown(&layout.plugin().join("rules"))?
        .into_iter()
        .filter(|p| {
            p.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("claude-"))
        });
    let mut safe = Vec::new();
    for path in paths {
        if resolves(&path)? || missing_target(&path) {
            safe.push(path);
        }
    }
    let mut result = entries(safe.into_iter().chain(agy).collect(), true)?;
    for path in [
        layout.codex.clone(),
        layout.codex.join("rules"),
        layout.codex_rules(),
    ] {
        let text = path == layout.codex_rules() && !path.is_symlink();
        if let Some(item) = super::entry(&path, text)? {
            result.insert(path, item);
        }
    }
    Ok(result)
}

fn resolves(path: &Path) -> Result<bool, Error> {
    match path.try_exists() {
        Err(e) if e.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error()) => Ok(false),
        result => Ok(result?),
    }
}

fn phone_rules(mut text: String) -> String {
    let start = "<!-- remote:start -->\n";
    let end = "<!-- remote:end -->\n";
    if let Some((before, tail)) = text.split_once(start)
        && let Some((rules, after)) = tail.split_once(end)
    {
        let rules = if cfg!(feature = "remote") { rules } else { "" };
        text = format!("{before}{rules}{after}");
    }
    text
}

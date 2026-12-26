use super::{Error, Layout, Path, PathBuf, list};

const ROOT: &[(&str, &str)] = &[
    ("orchestration.toml", "settings.toml"),
    ("orchestration-repo-snippets", "repo-snippets"),
    ("heavy-slots", "state/slots"),
    ("context-usage", "state/context-usage"),
    ("chrome-pr-tabs/pr-tabs-host", "state/pr-tabs/pr-tabs-host"),
    ("worker-reports", "reports"),
    ("hooks/guard-bash.log", "logs/guard/guard-bash.log"),
    (".orch-links", "setup/links"),
];
const COORD: &[(&str, &str)] = &[
    ("status", "status"),
    ("notes.md", "notes/notes.md"),
    ("notes.lock", "notes/notes.lock"),
    ("watchers/bindings", "state/bindings"),
    ("watchers/prod-context", "state/watchers"),
    ("worker-signals", "state/signals"),
    ("questions", "state/questions"),
    ("user-todo-state.json", "state/todo/user-todo-state.json"),
    ("user-todo-state.lock", "state/todo/user-todo-state.lock"),
    ("user-todo.md", "state/todo/user-todo.md"),
    ("user-todo.state.json", "state/todo/user-todo.state.json"),
    (
        "user-todo.state.json.lock",
        "state/todo/user-todo.state.json.lock",
    ),
    ("todo-answers", "state/todo/todo-answers"),
    ("usage-cache.json", "state/usage/usage-cache.json"),
    ("usage-cache.lock", "state/usage/usage-cache.lock"),
    ("quota-popup.json", "state/quota/quota-popup.json"),
    ("quota-popup.lock", "state/quota/quota-popup.lock"),
    ("usage-ledger.tsv", "state/usage/usage-ledger.tsv"),
    ("update-popup", "state/updates"),
    ("statusline-blocks", "state/usage/statusline-blocks"),
    ("open-work.json", "state/open-work/open-work.json"),
    ("gates", "state/gates"),
    ("legacy-map.tsv", "state/legacy/legacy-map.tsv"),
];

fn sidebar(name: &str) -> bool {
    let order = name.starts_with("agent-order-")
        && name.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(ext, "json" | "lock" | "renderer" | "start" | "error")
        });
    order || name.starts_with("sidebar") && Path::new(name).extension().is_some_and(|s| s == "txt")
}

pub(super) fn usage_cache(layout: &Layout, old: &Path, dest: &Path) -> bool {
    ["usage-cache.json", "statusline-blocks"]
        .iter()
        .any(|name| {
            old == layout.claude().join("coordinator").join(name)
                && dest == layout.orch.join("state/usage").join(name)
        })
        && old.is_file()
        && !dest.is_symlink()
        && (!dest.exists() || dest.is_file())
}

pub(super) fn panel_file(layout: &Layout, old: &Path, dest: &Path) -> bool {
    let Ok(name) = old.strip_prefix(layout.claude().join("coordinator")) else {
        return false;
    };
    matches!(
        name.to_str(),
        Some(
            "user-todo.md"
                | "user-todo.state.json"
                | "user-todo-state.json"
                | "user-todo-state.lock"
                | "open-work.json"
        )
    ) && old.is_file()
        && !dest.is_symlink()
        && (!dest.exists() || dest.is_file())
}

pub(super) fn runtime(layout: &Layout, old: &Path, dest: &Path) -> bool {
    if super::aliases::optional(layout, dest) && old.is_file() {
        return true;
    }
    if dest.parent() != Some(layout.orch.join("state/sidebar").as_path()) || !old.is_file() {
        return false;
    }
    let name = old.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    if dest.is_file() {
        return sidebar(name);
    }
    if name == "sidebar.txt" || name.starts_with("sidebar-") {
        return true;
    }
    name.strip_prefix("agent-order-")
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(hash, _)| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn group(dir: &str, name: &str) -> Option<&'static str> {
    match dir {
        "" if sidebar(name) => Some("state/sidebar"),
        "coordinator" if name.starts_with("usage-cache.") => Some("state/usage"),
        "coordinator" if name.starts_with("quota-popup.") => Some("state/quota"),
        "chrome-pr-tabs" if name.starts_with("host.log") => Some("logs/pr-tabs"),
        "chrome-pr-tabs"
            if name.starts_with("owners")
                && Path::new(name).extension().is_some_and(|s| s == "json") =>
        {
            Some("state/pr-tabs")
        }
        _ => None,
    }
}

pub(super) type Pairs = Vec<(PathBuf, PathBuf)>;

fn extras(layout: &Layout, dir: &str) -> Result<Pairs, Error> {
    let source = layout.claude().join(dir);
    let mut paths = list(&source)?;
    let records = layout.orch.join("setup/journal").join(dir);
    if records.is_symlink() {
        return Err(super::conflict(&records));
    }
    paths.extend(
        list(&records)?
            .iter()
            .filter_map(|p| Some(source.join(p.file_name()?))),
    );
    Ok(paths
        .into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?;
            let dest = layout.orch.join(group(dir, name)?).join(name);
            Some((p, dest))
        })
        .collect())
}

pub(in crate::external::setup) fn candidates(layout: &Layout) -> Result<Pairs, Error> {
    let join = |dir: &Path, table: &[(&str, &str)]| -> Pairs {
        table
            .iter()
            .map(|(p, d)| (dir.join(p), layout.orch.join(d)))
            .collect()
    };
    let mut pairs = join(&layout.claude(), ROOT);
    pairs.extend(join(&layout.claude().join("coordinator"), COORD));
    for dir in ["", "coordinator", "chrome-pr-tabs"] {
        pairs.extend(extras(layout, dir)?);
    }
    pairs.sort();
    pairs.dedup();
    Ok(pairs)
}

pub(super) fn validate_sources(layout: &Layout) -> Result<(), Error> {
    for dir in [
        "coordinator",
        "coordinator/watchers",
        "chrome-pr-tabs",
        "coordinator/v2",
        "hooks",
    ] {
        let path = layout.claude().join(dir);
        if path.is_symlink() {
            return Err(super::conflict(&path));
        }
    }
    Ok(())
}

pub(in crate::external::setup) fn rotated(
    layout: &Layout,
    old: &Path,
    dest: &Path,
) -> Result<bool, Error> {
    Ok(old == layout.claude().join("chrome-pr-tabs/host.log.1")
        && dest == layout.orch.join("logs/pr-tabs/host.log.1")
        && old.is_symlink()
        && std::fs::read_link(old)? == layout.orch.join("logs/pr-tabs/host.log"))
}

pub(super) fn check_link(
    layout: &Layout,
    old: &Path,
    dest: &Path,
    done: bool,
) -> Result<(), Error> {
    if (std::fs::read_link(old)? != dest && !rotated(layout, old, dest)?)
        || dest.is_symlink()
        || !done && !dest.try_exists()? && !super::aliases::optional(layout, dest)
    {
        return Err(super::conflict(old));
    }
    Ok(())
}

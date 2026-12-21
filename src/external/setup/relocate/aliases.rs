use super::{Error, Layout, Path, conflict, fs, parent, paths, symlink};

const DIRS: &[&str] = &[
    "repo-snippets",
    "status",
    "state/signals",
    "state/questions",
    "state/todo/todo-answers",
    "state/todo/todo-panel",
    "state/updates",
    "state/gates",
    "state/sidebar",
    "logs/watchers",
    "logs/guard",
    "logs/pr-tabs",
    "logs/setup",
];

pub(super) fn optional(layout: &Layout, dest: &Path) -> bool {
    let Ok(name) = dest.strip_prefix(&layout.orch) else {
        return false;
    };
    matches!(
        name.to_str(),
        Some(
            "notes/notes.md"
                | "notes/notes.lock"
                | "state/todo/user-todo.md"
                | "state/todo/user-todo.state.json"
                | "state/todo/user-todo.state.json.lock"
                | "state/usage/usage-ledger.tsv"
                | "state/usage/statusline-blocks"
                | "state/usage/usage-cache.json"
                | "state/usage/usage-cache.lock"
                | "state/quota/quota-popup.json"
                | "state/quota/quota-popup.lock"
                | "state/open-work/open-work.json"
                | "state/legacy/legacy-map.tsv"
                | "logs/guard/guard-bash.log"
        )
    )
}

pub(super) fn install(layout: &Layout) -> Result<(), Error> {
    for dir in DIRS {
        let target = layout.orch.join(dir);
        super::check_parent(layout, &target)?;
        if target.is_symlink() {
            return Err(conflict(&target));
        }
        fs::create_dir_all(target)?;
    }
    for (old, dest) in paths::candidates(layout)? {
        if dest.is_symlink() || !dest.try_exists()? && !optional(layout, &dest) {
            continue;
        }
        if old.is_symlink() && fs::read_link(&old)? == dest {
            continue;
        }
        if parent(&old)?.is_symlink() {
            return Err(conflict(&old));
        }
        fs::create_dir_all(parent(&old)?)?;
        fs::create_dir_all(parent(&dest)?)?;
        symlink(dest, old)?;
    }
    Ok(())
}

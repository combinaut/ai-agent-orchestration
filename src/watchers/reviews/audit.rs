use super::{Alert, BTreeMap, Paths, Result, Scope, State};
use crate::{
    domain::settings::Values,
    external::watch::{files, machine::output, read, roster},
};
use rustix::process::{Pid, test_kill_process};
use std::path::Path;

type Lines = BTreeMap<String, String>;
pub(super) fn collect(scope: &Scope, cfg: &Values, paths: &Paths) -> Result<Lines> {
    let mut lines = Lines::new();
    for r in roster::collect(cfg)?
        .rows
        .iter()
        .filter(|r| r.status == "blocked")
    {
        lines.insert(
            format!("blocked:{}", r.workspace),
            format!("BLOCKED worker {} {}", r.workspace, r.name),
        );
    }
    let dir = match cfg["ORCH_HEAVY_SLOTS_DIR"].as_str() {
        "" => paths.claude.root().join("heavy-slots"),
        v => v.into(),
    };
    for path in files(&dir)? {
        slot(&path, &mut lines)?;
    }
    for repo in &scope.clones {
        repository(Path::new(repo), cfg, &mut lines)?;
    }
    Ok(lines)
}
fn slot(path: &Path, lines: &mut Lines) -> Result<()> {
    let Some(name) = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.starts_with('.'))
    else {
        return Ok(());
    };
    if path.is_dir() {
        lines.insert(format!("slotdir:{name}"), format!("SLOTDIR {name}"));
        return Ok(());
    }
    let data = read(path, 65536)?;
    let pid = data
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|n| *n > 0)
        .and_then(Pid::from_raw);
    if let Some(pid) = pid
        && test_kill_process(pid) == Err(rustix::io::Errno::SRCH)
    {
        lines.insert(
            format!("slot:{name}"),
            format!("STALESLOT {name} pid={}", pid.as_raw_nonzero()),
        );
    }
    Ok(())
}
fn repository(root: &Path, cfg: &Values, lines: &mut Lines) -> Result<()> {
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    let packs = files(&root.join(".git/objects/pack"))?
        .iter()
        .filter(|p| p.extension().is_some_and(|v| v == "pack"))
        .count();
    let count = tree_count(root)?;
    let limit = cfg["ORCH_PACKS_MAX"].parse::<usize>().unwrap_or(50).max(1);
    if packs > limit {
        lines.insert(
            format!("packs:{name}"),
            format!(
                "PACKS {name} has over {} packs; automatic cleanup is not keeping up",
                (packs - 1) / limit * limit
            ),
        );
    }
    let limit = cfg["ORCH_WORKTREES_MAX"].parse::<usize>().unwrap_or(40);
    if count > limit {
        lines.insert(
            format!("trees:{name}"),
            format!(
                "WORKTREES {name} has over {} worktrees; merged ones are not being removed",
                limit.max((count - 1) / 20 * 20)
            ),
        );
    }
    Ok(())
}
pub(super) fn changes(old: &State, next: &State, out: &mut Vec<Alert>) {
    if !old.since.contains_key("baseline") {
        out.push(Alert::start(&format!(
            "AUDIT BASELINE github [{} active lines; see audit.json before.sources]",
            next.active.values().filter(|s| !s.is_empty()).count()
        )));
        return;
    }
    for (key, line) in &next.active {
        if !line.is_empty() && old.active.get(key) != Some(line) {
            out.push(Alert::start(line));
        }
    }
    for (key, line) in &old.active {
        if !line.is_empty() && !next.active.contains_key(key) {
            out.push(Alert::clear(&format!("CLEARED {line}")));
        }
    }
}

fn tree_count(root: &Path) -> Result<usize> {
    let trees = output(
        "git",
        &[
            "-C",
            &root.to_string_lossy(),
            "worktree",
            "list",
            "--porcelain",
        ],
    )?;
    let count = trees.lines().filter(|s| s.starts_with("worktree ")).count();

    Ok(count)
}

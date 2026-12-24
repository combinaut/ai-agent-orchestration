use super::{Lines, Path, Result, Values, files};
use crate::external::watch::{machine::output, read};
use rustix::process::{Pid, test_kill_process};
pub(super) fn slot(path: &Path, lines: &mut Lines) -> Result<()> {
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
pub(super) fn repository(root: &Path, cfg: &Values, lines: &mut Lines) -> Result<()> {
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

#[test]
fn published_lease() {
    use crate::{
        domain::slots::ProcessId,
        external::{
            files::{LockAttempt, SlotFolder},
            machine::Machine,
        },
    };
    let tmp = tempfile::tempdir().unwrap();
    let folder = SlotFolder::new(tmp.path().into());
    let Ok(LockAttempt::Acquired(lock)) = folder.try_lock(std::time::SystemTime::now(), &Machine)
    else {
        panic!()
    };
    let name = "a-job".parse().unwrap();
    let pid = ProcessId::own();
    let file = folder.publish(&lock, &name, pid).unwrap().unwrap();
    assert!(folder.owns(&name, pid, &file));
    drop(lock);
    let path = tmp.path().join("a-job");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{pid}\n"));
    let mut lines = Lines::new();
    slot(&path, &mut lines).unwrap();
    assert!(lines.is_empty());
    std::fs::write(&path, "999999999").unwrap();
    slot(&path, &mut lines).unwrap();
    assert!(lines.contains_key("slot:a-job"));
}

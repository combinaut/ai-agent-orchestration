use super::{Cleanup, Context, Finding, Result, Value, fingerprint, read};
use crate::external::doctor::{Exec, Probes};
use std::{collections::BTreeSet, io, path::Path};
mod mounts;

enum Prune {
    Empty,
    Ready(Cleanup),
    Offline(String),
}

impl Context {
    fn clones(&self) -> BTreeSet<String> {
        let saved = self.state.join("open-work/open-work.json");
        let data: Value = read(&saved)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        data["clones"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .chain(self.clone.to_str())
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn worktrees(&self) -> Result<Finding> {
        let mut finding = Finding::default();
        let clones = self.clones();
        for clone in &clones {
            match self.prunable(clone) {
                Ok(Prune::Ready(action)) => finding.cleanup.push(action),
                Ok(Prune::Offline(step)) => finding.needs_you.push(step),
                Ok(Prune::Empty) => (),
                Err(error) if clones.len() == 1 => return Err(error),
                Err(_) => finding
                    .needs_you
                    .push(format!("Check git -C {clone} worktree list --porcelain")),
            }
        }
        if finding.cleanup.is_empty() && finding.needs_you.is_empty() {
            return Ok(Finding::good(
                "No prunable worktree records in the install or known workspace clones.",
            ));
        }
        finding.message = finding
            .cleanup
            .iter()
            .map(Cleanup::description)
            .chain(finding.needs_you.iter().cloned())
            .collect::<Vec<_>>()
            .join(". ");
        Ok(finding)
    }

    fn prunable(&self, clone: &str) -> Result<Prune> {
        if !Path::new(clone).is_absolute() {
            return Err(super::super::Error::Invalid);
        }
        let listing = self.run(Exec::cmd("git").args([
            "-C",
            clone,
            "worktree",
            "list",
            "--porcelain",
            "-z",
        ]))?;
        assess(clone, &listing)
    }
}

fn assess(clone: &str, listing: &str) -> Result<Prune> {
    let mut count = 0;
    for record in listing.split("\0\0") {
        let mut fields = record.split('\0');
        let Some(path) = fields.next().and_then(|s| s.strip_prefix("worktree ")) else {
            continue;
        };
        if !fields.any(|s| s == "prunable" || s.starts_with("prunable ")) {
            continue;
        }
        if Path::new(path).try_exists()? {
            return Err(super::super::Error::Invalid);
        }
        if mounts::offline(Path::new(path))? {
            return Ok(Prune::Offline(format!(
                "{path} is on an unmounted drive. Connect the drive, or run git worktree prune in {clone} if it is gone for good."
            )));
        }
        count += 1;
    }
    if count == 0 {
        return Ok(Prune::Empty);
    }
    Ok(Prune::Ready(Cleanup::Prune {
        clone: clone.into(),
        count,
        fingerprint: fingerprint(listing.as_bytes()),
    }))
}

pub(in crate::external::doctor) fn prune(clone: &str, expected: &str) -> io::Result<()> {
    let ctx = Context::new(Probes::default());
    prune_in(&ctx, clone, expected)
}

fn prune_in(ctx: &Context, clone: &str, expected: &str) -> io::Result<()> {
    if !Path::new(clone).is_absolute() || !ctx.clones().contains(clone) {
        return Err(io::Error::other("unknown clone"));
    }
    let (fingerprint, count) = match ctx.prunable(clone).map_err(io::Error::other)? {
        Prune::Ready(Cleanup::Prune {
            fingerprint, count, ..
        }) => (fingerprint, count),
        Prune::Offline(step) => return Err(io::Error::other(step)),
        _ => return Err(io::Error::other("no prunable records")),
    };
    if fingerprint != expected {
        return Err(io::Error::other("worktrees changed. Recheck with r"));
    }
    ctx.run(Exec::cmd("git").args(["-C", clone, "worktree", "prune", "--expire", "now"]))
        .map_err(io::Error::other)?;
    println!("Pruned {count} records in {clone}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    fn git(root: &Path, args: &[&str]) {
        let out = Command::new("git")
            .env_clear()
            .env("HOME", root)
            .env("PATH", "/usr/bin:/bin")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn seed(root: &Path) {
        git(root, &["init", "-q"]);
        git(
            root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "--allow-empty",
                "-m",
                "seed",
            ],
        );
        git(root, &["worktree", "add", "--detach", "parent/missing"]);
        git(root, &["worktree", "add", "--detach", "locked"]);
        git(root, &["worktree", "lock", "locked"]);
        git(root, &["worktree", "add", "--detach", "live"]);
        fs::remove_dir_all(root.join("parent")).unwrap();
        fs::remove_dir_all(root.join("locked")).unwrap();
    }

    #[test]
    fn prune_preserves_live_and_locked_worktrees() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        seed(root);
        let mut ctx = Context::new(Probes::default());
        ctx.state = root.join("state");
        ctx.clone = root.to_owned();
        let clone = root.to_str().unwrap();
        let Prune::Ready(Cleanup::Prune {
            count, fingerprint, ..
        }) = ctx.prunable(clone).unwrap()
        else {
            panic!("missing plan")
        };
        assert_eq!(count, 1);
        assert!(prune_in(&ctx, clone, "old").is_err());
        prune_in(&ctx, clone, &fingerprint).unwrap();
        assert!(matches!(ctx.prunable(clone).unwrap(), Prune::Empty));
        assert!(root.join(".git/worktrees/locked/locked").is_file());
        assert!(root.join("live/.git").is_file());
    }
}

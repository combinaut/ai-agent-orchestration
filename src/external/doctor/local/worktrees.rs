use super::{Cleanup, Context, Finding, Value, fingerprint, read};
use crate::external::doctor::{Exec, Probes};
use std::{collections::BTreeSet, io, path::Path};
mod mounts;

#[derive(Default)]
struct Prune {
    count: usize,
    fingerprint: String,
    needs_you: Vec<String>,
}

impl Prune {
    fn add_to(self, clone: String, finding: &mut Finding) {
        if self.count > 0 {
            finding.cleanup.push(Cleanup::Prune {
                clone,
                count: self.count,
                fingerprint: self.fingerprint,
            });
        }
        finding.needs_you.extend(self.needs_you);
    }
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
            .map(|path| {
                let trimmed = path.trim_end_matches('/');
                if trimmed.is_empty() && path.starts_with('/') {
                    "/".to_owned()
                } else {
                    trimmed.to_owned()
                }
            })
            .collect()
    }

    pub(super) fn worktrees(&self) -> Finding {
        let mut finding = Finding::default();
        for clone in self.clones() {
            match self.prunable(&clone) {
                Ok(plan) => plan.add_to(clone, &mut finding),
                Err(error) => finding.needs_you.push(self.list_error(&clone, &error)),
            }
        }
        if finding.cleanup.is_empty() && finding.needs_you.is_empty() {
            return Finding::good(
                "No prunable worktree records in the install or known workspace clones.",
            );
        }
        finding.message = finding
            .cleanup
            .iter()
            .map(Cleanup::description)
            .chain(finding.needs_you.iter().cloned())
            .collect::<Vec<_>>()
            .join(". ");
        finding
    }

    fn list_error(&self, clone: &str, error: &io::Error) -> String {
        let folder = if self.clone == Path::new(clone) && !self.clone.is_dir() {
            "the orchestrator folder"
        } else {
            clone
        };
        format!(
            "Git could not list worktrees in {folder} ({error}). Restore access to the clone or remove it from your workspaces, then press r."
        )
    }

    fn prunable(&self, clone: &str) -> io::Result<Prune> {
        if !Path::new(clone).is_absolute() {
            return Err(io::Error::other("expected an absolute path"));
        }
        let listing = self.git_worktrees(clone, &["list", "--porcelain", "-z"])?;
        assess(clone, &listing)
    }

    fn git_worktrees(&self, clone: &str, args: &[&str]) -> io::Result<String> {
        let command = Exec::cmd("git").args(["-C", clone, "worktree"]).args(args);
        let output = self.output(command).map_err(|error| match error {
            super::super::Error::Io(error) => error,
            other => io::Error::other(other),
        })?;
        if !output.status.success() {
            let text = String::from_utf8_lossy(&output.stderr);
            let reason = text
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("Git returned no details");
            return Err(io::Error::other(
                reason
                    .trim_start_matches("fatal: ")
                    .chars()
                    .take(160)
                    .collect::<String>(),
            ));
        }
        String::from_utf8(output.stdout).map_err(io::Error::other)
    }
}

fn assess(clone: &str, listing: &str) -> io::Result<Prune> {
    let records = listing.split("\0\0").filter_map(|record| {
        let mut fields = record.strip_prefix("worktree ")?.split('\0');
        Some((fields.next()?, fields))
    });
    let mut paths = BTreeSet::new();
    if let Some((path, _)) = records.clone().find(|(path, _)| !paths.insert(*path)) {
        return Ok(Prune {
            needs_you: vec![format!(
                "Git lists {path} twice in {clone}. Check both records and repair the worktree links before pruning."
            )],
            ..Prune::default()
        });
    }
    let mut plan = Prune {
        fingerprint: fingerprint(listing.as_bytes()),
        ..Prune::default()
    };
    for (path, mut fields) in records {
        if !fields.any(|s| s == "prunable" || s.starts_with("prunable ")) {
            continue;
        }
        if !Path::new(path).is_absolute() {
            return Err(io::Error::other("Git returned a relative worktree path"));
        }
        if let Some(reason) = blocked(clone, path)? {
            return Ok(Prune {
                needs_you: vec![reason],
                ..Prune::default()
            });
        }
        plan.count += 1;
    }
    Ok(plan)
}

fn blocked(clone: &str, path: &str) -> io::Result<Option<String>> {
    if mounts::offline(Path::new(path))? {
        return Ok(Some(format!(
            "{path} is on an unmounted drive. Connect the drive, or run git worktree prune in {clone} if it is gone for good."
        )));
    }
    match Path::new(path).join(".git").symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Ok(_) => Ok(Some(format!(
            "{path} still has a .git entry. Keep the record and repair the worktree link in {clone}."
        ))),
        Err(error) => Err(io::Error::other(format!(
            "Cannot read {path}/.git: {error}"
        ))),
    }
}

pub(in crate::external::doctor) fn prune(clone: &str, expected: &str) -> io::Result<usize> {
    let ctx = Context::new(Probes::default());
    prune_in(&ctx, clone, expected)
}

fn prune_in(ctx: &Context, clone: &str, expected: &str) -> io::Result<usize> {
    if !Path::new(clone).is_absolute() || !ctx.clones().contains(clone) {
        return Err(io::Error::other("unknown clone"));
    }
    let plan = ctx.prunable(clone)?;
    if plan.count == 0 {
        return Err(io::Error::other(
            plan.needs_you
                .first()
                .cloned()
                .unwrap_or_else(|| "no prunable records".into()),
        ));
    }
    if plan.fingerprint != expected {
        return Err(io::Error::other("worktrees changed. Recheck with r"));
    }
    let count = plan.count;
    ctx.git_worktrees(clone, &["prune", "--expire", "now"])?;
    println!("Pruned {count} records in {clone}");
    Ok(count)
}

#[cfg(test)]
mod tests;

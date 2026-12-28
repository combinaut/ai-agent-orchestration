use super::{Context, Prune, io};

pub(super) fn prune_protected(ctx: &Context, clone: &str, plan: &Prune) -> io::Result<()> {
    let mut locked = Vec::new();
    let mut result = protect_and_prune(ctx, clone, plan, &mut locked);
    for path in locked {
        if let Err(error) = ctx.git_worktrees(clone, &["unlock", "--", path]) {
            result = Err(io::Error::other(format!(
                "Could not release the temporary worktree lock on {path}: {error}"
            )));
        }
    }
    result
}

fn protect_and_prune<'a>(
    ctx: &Context,
    clone: &str,
    plan: &'a Prune,
    locked: &mut Vec<&'a str>,
) -> io::Result<()> {
    for path in &plan.protected {
        ctx.git_worktrees(
            clone,
            &["lock", "--reason", "Doctor protecting .git", "--", path],
        )?;
        locked.push(path);
    }
    if !locked.is_empty() {
        let current = ctx.prunable(clone)?;
        if current.count != plan.count || !current.protected.is_empty() {
            return Err(io::Error::other("Worktrees changed. Recheck with r"));
        }
    }
    ctx.git_worktrees(clone, &["prune", "--expire", "now"])?;
    Ok(())
}

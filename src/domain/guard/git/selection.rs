use super::{Branch, Repo, protected};

pub(super) enum Selection<'a> {
    Files,
    Previous,
    Named { name: &'a str, created: bool },
    Unknown,
}

impl Repo<'_> {
    pub(super) fn selection<'a>(&self, words: &[&'a str], branch: &Branch) -> Selection<'a> {
        let (name, created) = match words {
            ["checkout", rest @ ..] if file_checkout(rest) => return Selection::Files,
            ["switch" | "checkout", "-" | "@{-1}"] => return Selection::Previous,
            [_, flag, name, ..] if create(flag) => (*name, true),
            ["switch" | "checkout", "--track" | "-t", remote] => {
                let short = remote.strip_prefix("refs/remotes/").unwrap_or(remote);
                let Some((_, name)) = short.split_once('/') else {
                    return Selection::Unknown;
                };
                (name, true)
            }
            ["checkout", name] if plain(name) && self.stays_on_branch(name, branch) => {
                return Selection::Files;
            }
            ["switch" | "checkout", name] => (*name, false),
            _ => return Selection::Unknown,
        };
        if plain(name) {
            Selection::Named { name, created }
        } else {
            Selection::Unknown
        }
    }

    fn stays_on_branch(&self, name: &str, branch: &Branch) -> bool {
        if matches!(name, "HEAD" | "@") || name.contains(['*', '?', '[', '{']) {
            return true;
        }
        let local = format!("refs/heads/{name}");
        if matches!(name, "main" | "master")
            || !self
                .read(&["show-ref", "--verify", "--hash", &local])
                .is_empty()
        {
            return false;
        }
        let on_protected = match branch {
            Branch::Original => protected(&self.branch()),
            Branch::Named { name, .. } => protected(name),
            Branch::Unknown => true,
        };
        let remote = format!("refs/remotes/*/{name}");
        !on_protected
            || self
                .read(&["for-each-ref", "--count=1", "--format=%(refname)", &remote])
                .is_empty()
    }
}

pub(super) fn create(flag: &str) -> bool {
    matches!(
        flag,
        "-b" | "-B" | "-c" | "-C" | "--create" | "--force-create"
    )
}

fn plain(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.contains(['$', '`']) && !name.contains("@{")
}

fn file_checkout(args: &[&str]) -> bool {
    args.iter().any(|a| {
        matches!(
            *a,
            "--ours" | "--theirs" | "-p" | "--patch" | "--pathspec-from-file"
        ) || a.starts_with("--pathspec-from-file=")
    }) || matches!(args, [tree, path, ..] if !tree.starts_with('-') && !path.starts_with('-'))
}

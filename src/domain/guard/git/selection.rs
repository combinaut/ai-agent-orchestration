use super::Repo;
use crate::domain::guard::Content;

pub(super) enum Selection<'a> {
    Files,
    Previous,
    Named { name: &'a str, created: bool },
    Unknown,
}

impl Repo<'_> {
    pub(super) fn selection<'a>(&self, words: &[&'a str]) -> Selection<'a> {
        let (name, created) = match words {
            ["checkout", rest @ ..] if file_checkout(rest) => return Selection::Files,
            ["switch" | "checkout", "-" | "@{-1}"] => return Selection::Previous,
            [
                "switch",
                "-c" | "-C" | "--create" | "--force-create",
                name,
                ..,
            ]
            | ["checkout", "-b" | "-B", name, ..]
                if words.len() <= 4 =>
            {
                (*name, true)
            }
            ["switch" | "checkout", "--track" | "-t", remote] => {
                let short = remote.strip_prefix("refs/remotes/").unwrap_or(remote);
                let Some((_, name)) = short.split_once('/') else {
                    return Selection::Unknown;
                };
                (name, true)
            }
            ["switch", name] => (*name, false),
            ["checkout", name] if self.local_branch(name) => (*name, false),
            ["checkout", name] if self.remote_branch(name) => (*name, true),
            ["checkout", name] if self.is_path(name) => return Selection::Files,
            _ => return Selection::Unknown,
        };
        if valid_name(name) {
            Selection::Named { name, created }
        } else {
            Selection::Unknown
        }
    }

    fn is_path(&self, name: &str) -> bool {
        !name.starts_with('-') && !matches!(self.f.file(&self.cwd.join(name), 0), Content::Missing)
    }

    fn remote_branch(&self, name: &str) -> bool {
        if !valid_name(name) {
            return false;
        }
        let pattern = format!("refs/remotes/*/{name}");
        let refs = self.read(&["for-each-ref", "--format=%(refname)", &pattern]);
        match refs.lines().count() {
            0 => false,
            1 => true,
            _ => {
                let remote = self.read(&["config", "--get", "checkout.defaultRemote"]);
                refs.lines()
                    .any(|r| r == format!("refs/remotes/{remote}/{name}"))
            }
        }
    }

    fn local_branch(&self, name: &str) -> bool {
        let reference = format!("refs/heads/{name}");
        !self
            .read(&["show-ref", "--verify", "--hash", &reference])
            .is_empty()
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
}

fn file_checkout(args: &[&str]) -> bool {
    args.iter().any(|a| {
        matches!(
            *a,
            "--ours" | "--theirs" | "-p" | "--patch" | "--pathspec-from-file"
        ) || a.starts_with("--pathspec-from-file=")
    }) || matches!(args, [tree, path, ..] if !tree.starts_with('-') && !path.starts_with('-'))
}

use super::{Error, Path, originals::Legacy};
use crate::external::setup::{checkout, git};

impl Legacy {
    pub(super) fn revision(clone: &Path) -> Result<Option<String>, Error> {
        if !clone.join(".git").try_exists()? {
            return Ok(None);
        }
        Ok(Some(
            git(clone, &["rev-parse", "--verify", "HEAD"])?
                .trim()
                .into(),
        ))
    }

    pub(super) fn check_checkout(&self, clone: &Path) -> Result<(), Error> {
        if !clone.exists() || self.commit.is_some() && Self::revision(clone)? != self.commit {
            return Err(self.checkout_help(clone));
        }
        let guard = clone.join("hooks/guard-bash.py");
        if !guard.is_file() {
            return Err(missing_target(&guard));
        }
        for target in self.links.values() {
            if !target.try_exists()? {
                return Err(missing_target(target));
            }
        }
        Ok(())
    }

    fn checkout_help(&self, clone: &Path) -> Error {
        let dir = quote(&clone.to_string_lossy());
        let create = if clone.exists() {
            String::new()
        } else {
            format!("\ngit clone {} {dir}", quote(&checkout::url()))
        };
        let checkout = self.commit.as_ref().map_or_else(String::new, |commit| {
            let commit = quote(commit);
            if !clone.exists() || can_reset_main(clone, &commit) {
                return format!("\ngit -C {dir} checkout --no-overwrite-ignore -B main {commit}");
            }
            format!("\ngit -C {dir} checkout --no-overwrite-ignore {commit}\nThe clone will be on no branch.")
        });
        Error::Refused(format!(
            "Restore the original checkout at {} and run uninstall again.{create}{checkout}",
            clone.display()
        ))
    }
}

fn can_reset_main(clone: &Path, commit: &str) -> bool {
    let Ok(main) = git(clone, &["rev-parse", "--verify", "refs/heads/main"]) else {
        return false;
    };
    if main.trim() == commit {
        return true;
    }
    git(
        clone,
        &[
            "merge-base",
            "--is-ancestor",
            "refs/heads/main",
            "main@{upstream}",
        ],
    )
    .is_ok()
        && git(
            clone,
            &["merge-base", "--is-ancestor", commit, "refs/heads/main"],
        )
        .is_ok()
}

fn missing_target(path: &Path) -> Error {
    Error::Refused(format!(
        "Restore the missing file or directory at {} and run uninstall again.",
        path.display()
    ))
}

fn quote(word: &str) -> String {
    shlex::try_quote(word).unwrap_or_default().into_owned()
}

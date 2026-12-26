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
        if self.commit.is_some() && Self::revision(clone)? != self.commit {
            return Err(self.checkout_help(clone, clone));
        }
        let guard = clone.join("hooks/guard-bash.py");
        if !guard.is_file() {
            return Err(self.checkout_help(clone, &guard));
        }
        for target in self.links.values() {
            if !target.try_exists()? {
                return Err(self.checkout_help(clone, target));
            }
        }
        Ok(())
    }

    fn checkout_help(&self, clone: &Path, missing: &Path) -> Error {
        let mut text = format!("Check {} before restoring the old kit.", missing.display());
        let dir = quote(&clone.to_string_lossy());
        if !clone.exists() {
            text.push_str(&format!("\ngit clone {} {dir}", quote(&checkout::url())));
        }
        if let Some(commit) = &self.commit {
            text.push_str(&format!("\ngit -C {dir} checkout {}", quote(commit)));
        }
        Error::Refused(text)
    }
}

fn quote(word: &str) -> String {
    shlex::try_quote(word).unwrap_or_default().into_owned()
}

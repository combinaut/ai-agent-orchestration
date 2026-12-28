use super::git::Repo;
use super::{Content, Denial};
use std::path::{Path, PathBuf};
impl Repo<'_> {
    pub(super) fn same_tree(&self, cwd: &Path) -> bool {
        if self.cwd == cwd {
            return true;
        }
        let query = &["rev-parse", "--show-toplevel"];
        let root = self.read(query);
        !root.is_empty() && root == self.f.git(cwd, &[], query)
    }
    pub(super) fn broad(&self, reason: &str) -> Denial {
        let state = self
            .checkout()
            .and_then(|root| root.map_or(Ok(false), |p| self.f.big(&p)));
        match state {
            Ok(true) => Some(reason.into()),
            Ok(false) => None,
            Err(detail) => Some(format!(
                "Cannot load the repo settings ({detail}); broad Git reads are denied. Fix the file, or use scoped rg."
            )),
        }
    }
    fn checkout(&self) -> Result<Option<PathBuf>, String> {
        let dirs = self.f.git(
            &self.cwd,
            &self.identity,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--git-dir",
                "--git-common-dir",
            ],
        );
        let Some((git, common)) = dirs.split_once('\n') else {
            return Ok(None);
        };
        if git != common {
            let Content::Text(link) = self.f.file(&Path::new(git).join("gitdir"), 4096) else {
                return Ok(None);
            };
            return Ok(Path::new(link.trim()).parent().map(Path::to_owned));
        }
        if git.ends_with("/.git") {
            return Ok(Path::new(git).parent().map(Path::to_owned));
        }
        self.separate(git)
    }
    fn separate(&self, git: &str) -> Result<Option<PathBuf>, String> {
        let opt = format!("--git-dir={git}");
        let config = |args: &[&str]| self.f.git(&self.cwd, &[&opt], args);
        let tree = config(&["config", "--get", "core.worktree"]);
        if !tree.is_empty() {
            return Ok(Some(Path::new(git).join(tree)));
        }
        if config(&["config", "--bool", "--get", "core.bare"]) == "true" {
            return Ok(None);
        }
        if self.identity.iter().any(|s| s.starts_with("--work-tree")) {
            return Err(format!(
                "{git} names no checkout and --work-tree is not trusted"
            ));
        }
        let root = self.read(&["rev-parse", "--show-toplevel"]);
        Ok((!root.is_empty()).then(|| root.into()))
    }
}

use super::{Checkout, Error, Layout, Path, PathBuf, child, env, read};

pub(super) fn git(root: &Path, args: &[&str]) -> Result<String, Error> {
    let result = child::run("git", |command| {
        command
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
            .arg(root)
            .args(args)
            .env("GIT_NO_LAZY_FETCH", "1")
    })?;
    if !result.exit_status.success() {
        return Err(Error::Probe(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    String::from_utf8(result.stdout).map_err(|_| Error::Probe("non-UTF-8 git output".into()))
}

pub(super) fn checkout(repo: &Path) -> Result<Checkout, Error> {
    if !repo.try_exists()? {
        return Ok(Checkout::Missing);
    }
    if !repo.join(".git").exists() {
        return Err(Error::Refused(format!(
            "{} is not a git clone",
            repo.display()
        )));
    }
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Ok(Checkout::Dirty);
    }
    if !git(
        repo,
        &["rev-list", "-1", "HEAD", "--not", "--remotes=origin"],
    )?
    .is_empty()
    {
        return Ok(Checkout::Unpublished);
    }
    upstream(repo)
}

fn upstream(repo: &Path) -> Result<Checkout, Error> {
    match git(
        repo,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    ) {
        Ok(name) if name.starts_with("origin/") => (),
        Ok(_) | Err(Error::Probe(_)) => return Ok(Checkout::NoUpstream),
        Err(error) => return Err(error),
    }
    let head = git(repo, &["rev-parse", "HEAD"])?;
    if head == git(repo, &["rev-parse", "@{u}"])? {
        return Ok(Checkout::Current);
    }
    if git(repo, &["merge-base", "HEAD", "@{u}"])? != head {
        return Err(Error::Refused(
            "clone cannot fast-forward to its upstream".into(),
        ));
    }
    Ok(Checkout::Behind)
}

pub(super) struct Source {
    pub(super) root: PathBuf,
    pub(super) revision: &'static str,
}

impl Source {
    pub(super) fn select(
        source: Option<PathBuf>,
        layout: &Layout,
        checkout: &Checkout,
    ) -> Result<Self, Error> {
        let root = if *checkout == Checkout::Missing {
            source.unwrap_or(env::current_dir()?)
        } else {
            layout.repo.clone()
        };
        let revision = if *checkout == Checkout::Behind {
            "@{u}"
        } else {
            "HEAD"
        };
        Ok(Self {
            root: root.canonicalize()?,
            revision,
        })
    }

    pub(super) fn text(&self, path: &Path) -> Result<String, Error> {
        if self.revision == "HEAD" {
            return read(&self.root.join(path));
        }
        git(
            &self.root,
            &["show", &format!("{}:{}", self.revision, path.display())],
        )
    }
}

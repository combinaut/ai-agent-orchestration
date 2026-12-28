use super::{Checkout, Error, Layout, Path, PathBuf, child, env, read};

pub(super) fn git(root: &Path, args: &[&str]) -> Result<String, Error> {
    git_with_limit(root, args, child::LIMIT)
}

fn git_with_limit(root: &Path, args: &[&str], limit: std::time::Duration) -> Result<String, Error> {
    let result = child::timed("git", limit, |command| {
        command
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
            .arg(root)
            .args(args)
            .env("GIT_NO_LAZY_FETCH", "1")
    })?;
    if !result.status.success() {
        return Err(Error::Probe(format!(
            "git {}: {}",
            match args {
                ["-c", _, verb, ..] => verb,
                _ => args[0],
            },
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
        let root = source.unwrap_or(if *checkout == Checkout::Missing {
            env::current_dir()?
        } else {
            layout.repo.clone()
        });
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

const DEFAULT_URL: &str = "https://github.com/combinaut/ai-agent-orchestration.git";

pub(super) fn url() -> String {
    super::variable("ORCH_REPO_URL").unwrap_or_else(|| DEFAULT_URL.into())
}

fn normalized(value: &str) -> &str {
    let value = value.trim_end_matches('/');
    value.strip_suffix(".git").unwrap_or(value)
}

fn same_origin(found: &str, expected: &str) -> bool {
    normalized(found) == normalized(expected)
        || matches!(
            normalized(found),
            "https://github.com/combinaut/ai-agent-orchestration"
                | "git@github.com:combinaut/ai-agent-orchestration"
                | "ssh://git@github.com/combinaut/ai-agent-orchestration"
        )
}

pub(super) fn fetch(repo: &Path, url: &str) -> Result<(), Error> {
    validate_origin(repo, url)?;
    let args = &[
        "-c",
        "remote.origin.followRemoteHEAD=never",
        "fetch",
        "--no-write-fetch-head",
        "--no-auto-gc",
        "origin",
    ];
    git_with_limit(repo, args, child::DOWNLOAD).map(drop)
}

pub(super) fn validate_origin(repo: &Path, expected: &str) -> Result<(), Error> {
    if !git(repo, &["status", "--porcelain"])?.is_empty() {
        return Err(Error::Refused("clone has local changes".into()));
    }
    let origin = git(repo, &["remote", "get-url", "origin"])?;
    if !same_origin(origin.trim_end(), expected) {
        return Err(Error::Refused(format!(
            "{} has a different origin",
            repo.display()
        )));
    }
    Ok(())
}

#[test]
fn official_origins() {
    for origin in [
        "git@github.com:combinaut/ai-agent-orchestration.git",
        "ssh://git@github.com/combinaut/ai-agent-orchestration",
        "https://github.com/combinaut/ai-agent-orchestration/",
    ] {
        assert!(same_origin(origin, DEFAULT_URL));
    }
    assert!(!same_origin(
        "https://github.com/other/ai-agent-orchestration",
        DEFAULT_URL
    ));
}

pub(super) fn review(
    layout: &Layout,
    source: Option<PathBuf>,
    blocked: bool,
    staged: bool,
) -> Result<(Checkout, Option<PathBuf>), Error> {
    let mut state = super::inspect_checkout(layout, blocked)?;
    let mut source = source;
    if state != Checkout::Missing && !staged {
        source = None;
    }
    if let Some(root) = source.as_ref()
        && !blocked
        && state != Checkout::Missing
    {
        if git(root, &["rev-parse", "HEAD"])? != git(&layout.repo, &["rev-parse", "HEAD"])?
            || state.refusal().is_some()
        {
            return Err(Error::Refused(
                "The checkout changed. Review setup again.".into(),
            ));
        }
        state = checkout(root)?;
    }
    Ok((state, source))
}

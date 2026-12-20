use crate::domain::setup::{
    Checkout, Destination, Entry, Error, Facts, Herdr, System, config::Settings, targets,
};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::Command,
};

mod child;
mod files;
mod machine;

fn variable(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|e| Error::Read(path.into(), e))
}

fn list(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    match fs::read_dir(dir) {
        Ok(items) => {
            let mut paths = items
                .map(|e| e.map(|x| x.path()))
                .collect::<Result<Vec<_>, _>>()?;
            paths.sort();
            Ok(paths)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(Error::Read(dir.into(), e)),
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String, Error> {
    let result = child::run(
        Command::new("git")
            .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
            .arg(root)
            .args(args)
            .env("GIT_NO_LAZY_FETCH", "1"),
    )?;
    if !result.status.success() {
        return Err(Error::Refused(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    String::from_utf8(result.stdout).map_err(|_| Error::Refused("non-UTF-8 git output".into()))
}

fn checkout(repo: &Path) -> Result<Checkout, Error> {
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
    if !git(
        repo,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .is_ok_and(|s| s.starts_with("origin/"))
    {
        return Ok(Checkout::NoUpstream);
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

fn config_path(dir: &Path) -> Result<PathBuf, Error> {
    let Some(path) = variable("ORCH_CONFIG") else {
        return Ok(dir.join("orchestration.toml"));
    };
    let absolute = env::current_dir()?.join(path);
    if !absolute.is_file() {
        return Err(Error::Refused(format!(
            "ORCH_CONFIG is not a regular file: {}",
            absolute.display()
        )));
    }
    Ok(absolute)
}

fn load_settings(home: &Path, links_only: bool) -> Result<Settings, Error> {
    let dir = home.join(".claude");
    let path = config_path(&dir)?;
    if path.is_symlink() && !path.try_exists()? {
        return Err(Error::Refused(format!(
            "dangling settings link: {}",
            path.display()
        )));
    }
    if !path.try_exists()? {
        let mut settings = Settings::parse(path, "")?;
        let old = dir.join("orchestration.env");
        if old.is_file() {
            settings.migrate(home, &old, &read(&old)?)?;
        }
        return Ok(settings);
    }
    let result = Settings::parse(path.clone(), &read(&path)?);
    if links_only && result.is_err() {
        return Ok(Settings {
            path,
            ..Settings::default()
        });
    }
    result
}

fn settings(home: &Path, adapter: Option<String>, links_only: bool) -> Result<Settings, Error> {
    let mut s = load_settings(home, links_only)?;
    if !links_only && let Some(name) = adapter.or_else(|| variable("ORCH_ENV")) {
        s.environment(&name)?;
    }
    if let Some(v) = variable("ORCH_WATCHERS_SERVICE") {
        s.services = v == "1";
    }
    if let Some(v) = variable("ORCH_LEGACY_MAP_REPO") {
        s.families.legacy = !v.is_empty();
    }
    Ok(s)
}

fn clone_path(home: &Path, settings: &Settings) -> Result<PathBuf, Error> {
    let repo = variable("ORCH_REPO_PATH")
        .or_else(|| settings.repo.clone())
        .filter(|s| !s.is_empty())
        .map_or_else(
            || home.join(".claude/ai-agent-orchestration"),
            |p| {
                p.strip_prefix("~/")
                    .map_or_else(|| PathBuf::from(&p), |s| home.join(s))
            },
        );
    let absolute = env::current_dir()?.join(repo);
    let parent = absolute
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| Error::Refused("no accessible parent for clone".into()))?;
    Ok(parent.canonicalize()?.join(
        absolute
            .strip_prefix(parent)
            .map_err(|_| Error::Refused("invalid clone path".into()))?,
    ))
}

fn initial_facts(links_only: bool, adapter: Option<String>) -> Result<Facts, Error> {
    let home =
        PathBuf::from(variable("HOME").ok_or_else(|| Error::Refused("HOME is unset".into()))?);
    let settings = settings(&home, adapter, links_only)?;
    let repo = clone_path(&home, &settings)?;
    let system = match env::consts::OS {
        "macos" => System::Mac,
        "linux" => System::Linux,
        _ => return Err(Error::Refused("unsupported platform".into())),
    };
    let codex = variable("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from);
    Ok(Facts {
        home,
        repo,
        codex,
        system,
        links_only,
        settings,
        ..Facts::default()
    })
}

pub(crate) fn inspect(
    source: Option<PathBuf>,
    links_only: bool,
    adapter: Option<String>,
) -> Result<Facts, Error> {
    let mut f = initial_facts(links_only, adapter)?;
    let manifest = f.claude().join(".orch-links");
    if manifest.is_file() {
        f.manifest = Some(read(&manifest)?.lines().map(PathBuf::from).collect());
    }
    if links_only && f.manifest.is_none() {
        return Ok(f);
    }
    f.lock = machine::lock(&f.claude().join(".orch-install.lock"))?;
    if f.lock.is_some() {
        return Ok(f);
    }
    f.checkout = checkout(&f.repo)?;
    let root = match f.checkout {
        Checkout::Missing => source.unwrap_or(env::current_dir()?).canonicalize()?,
        Checkout::Current | Checkout::Behind => f.repo.canonicalize()?,
        _ => return Ok(f),
    };
    machine::preflight(&mut f, &root)?;
    files::collect(&mut f, &root)?;
    if !links_only {
        machine::services(&mut f, &root)?;
    }
    Ok(f)
}

#[cfg(test)]
mod tests;

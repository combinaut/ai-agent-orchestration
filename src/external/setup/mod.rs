use crate::domain::setup::{
    Checkout, Destination, Entry, Error, Facts, Herdr, Instructions, Integration, Inventory,
    Layout, System, Units, config::Settings, targets,
};
use std::{
    collections::{BTreeMap, BTreeSet},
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
        return Err(Error::Probe(format!(
            "git {}: {}",
            args[0],
            String::from_utf8_lossy(&result.stderr).trim()
        )));
    }
    String::from_utf8(result.stdout).map_err(|_| Error::Probe("non-UTF-8 git output".into()))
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
    let mut settings = load_settings(home, links_only)?;
    if !links_only && let Some(name) = adapter.or_else(|| variable("ORCH_ENV")) {
        settings.environment(&name)?;
    }
    if let Some(v) = variable("ORCH_WATCHERS_SERVICE") {
        settings.services = v == "1";
    }
    if let Some(v) = variable("ORCH_LEGACY_MAP_REPO") {
        settings.families.legacy = !v.is_empty();
    }
    for key in [
        "ORCH_PATH",
        "ORCH_HERDR_BIN",
        "ORCH_HERDR_SOCKET",
        "ORCH_LEGACY_MAP_REPO",
        "ORCH_PR_AUTHOR",
    ] {
        if let Some(value) = variable(key) {
            settings.placeholders.insert(key.into(), value);
        }
    }
    Ok(settings)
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

struct Source {
    root: PathBuf,
    revision: &'static str,
}

impl Source {
    fn select(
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

    fn text(&self, path: &Path) -> Result<String, Error> {
        if self.revision == "HEAD" {
            return read(&self.root.join(path));
        }
        git(
            &self.root,
            &["show", &format!("{}:{}", self.revision, path.display())],
        )
    }
}

fn layout(home: PathBuf, settings: &Settings) -> Result<Layout, Error> {
    let repo = clone_path(&home, settings)?;
    let system = match env::consts::OS {
        "macos" => System::Mac,
        "linux" => System::Linux,
        _ => return Err(Error::Refused("unsupported platform".into())),
    };
    let codex = variable("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from);
    Ok(Layout {
        home,
        repo,
        codex,
        system,
    })
}

#[derive(Default)]
struct Inputs {
    inventory: Inventory,
    integration: Integration,
    instructions: Instructions,
    units: Units,
    entries: BTreeMap<PathBuf, Entry>,
}

fn gather(
    layout: &Layout,
    settings: &Settings,
    source: &Source,
    manifest: Option<&BTreeSet<PathBuf>>,
    links_only: bool,
) -> Result<Inputs, Error> {
    machine::preflight()?;
    let inventory = files::inventory(source)?;
    let instructions = files::rules(layout, source, &inventory)?;
    let integration = if links_only {
        Integration::default()
    } else {
        machine::integration(layout, source, settings.herdr)?
    };
    let units = if links_only {
        Units::default()
    } else {
        machine::services(layout, source, settings, &inventory)?
    };
    let mut entries = files::links(layout, &inventory, manifest)?;
    entries.extend(files::rule_entries(layout)?);
    if !links_only {
        entries.extend(files::personal_entries(
            layout,
            settings,
            &units,
            &integration,
        )?);
    }
    Ok(Inputs {
        inventory,
        integration,
        instructions,
        units,
        entries,
    })
}

pub(crate) fn inspect(
    source: Option<PathBuf>,
    links_only: bool,
    adapter: Option<String>,
) -> Result<Facts, Error> {
    let home = variable("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Error::Refused("HOME is unset".into()))?;
    let settings = settings(&home, adapter, links_only)?;
    let layout = layout(home, &settings)?;
    let claude = layout.claude();
    let manifest = files::manifest(&claude)?;
    let lock = machine::lock(&claude.join(".orch-install.lock"))?;
    let blocked = lock.is_some() || (links_only && manifest.is_none());
    let checkout = (!blocked)
        .then(|| checkout(&layout.repo))
        .transpose()?
        .unwrap_or_default();
    let inputs = if blocked || checkout.refusal().is_some() {
        Inputs::default()
    } else {
        let source = Source::select(source, &layout, &checkout)?;
        gather(&layout, &settings, &source, manifest.as_ref(), links_only)?
    };
    Ok(Facts {
        shared_skills_alias: files::shared_skills_alias(&layout),
        layout,
        settings,
        checkout,
        links_only,
        manifest,
        lock,
        entries: inputs.entries,
        inventory: inputs.inventory,
        instructions: inputs.instructions,
        integration: inputs.integration,
        units: inputs.units,
    })
}

#[cfg(test)]
mod tests;

use super::{Action, Error, Facts};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    str::FromStr,
};

#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) path: PathBuf,
    pub(crate) repo: Option<String>,
    pub(crate) herdr: bool,
    pub(crate) services: bool,
    pub(crate) families: Families,
    pub(crate) values: BTreeMap<String, String>,
    pub(crate) update: bool,
    pub(crate) migration: Option<PathBuf>,
    pub(crate) snippets: Vec<RepoName>,
}

#[derive(Default)]
pub(crate) struct Families {
    pub(crate) author: bool,
    pub(crate) usage: bool,
    pub(crate) legacy: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RepoName(String);

impl FromStr for RepoName {
    type Err = Error;
    fn from_str(raw: &str) -> Result<Self, Error> {
        let invalid = || Error::Refused("invalid repo name".into());
        let (owner, name) = raw.split_once('/').ok_or_else(invalid)?;
        if matches!(owner, "" | "." | "..") || matches!(name, "" | "." | "..") || name.contains('/')
        {
            return Err(invalid());
        }
        Ok(Self(raw.into()))
    }
}

impl RepoName {
    fn snippet(&self) -> PathBuf {
        PathBuf::from(format!("orchestration-repo-snippets/{}.toml", self.0))
    }
}

enum Setting {
    Repo(String),
    Herdr(bool),
    Services(bool),
    Author(bool),
    Legacy(bool),
    Usage(bool),
    Remotes(Vec<RepoName>),
    Other,
}

fn herdr(value: &str) -> Result<bool, Error> {
    match value {
        "herdr" | "" => Ok(true),
        "none" => Ok(false),
        _ => Err(Error::Refused(format!("unknown env: {value}"))),
    }
}

fn parse_line(path: &Path, line: &str) -> Result<Setting, Error> {
    let (key, raw) = line
        .trim_start_matches("export ")
        .split_once('=')
        .ok_or_else(|| Error::Refused(format!("cannot convert {}", path.display())))?;
    let value = raw.trim_matches(['\'', '"']);
    Ok(match key {
        "ORCH_REPO_PATH" => Setting::Repo(value.into()),
        "ORCH_ENV" => Setting::Herdr(herdr(value)?),
        "ORCH_WATCHERS_SERVICE" => Setting::Services(value == "1"),
        "ORCH_PR_AUTHOR" => Setting::Author(!value.is_empty()),
        "ORCH_LEGACY_MAP_REPO" => Setting::Legacy(!value.is_empty()),
        "ORCH_HERDR_USAGE_AUTO_REFRESH" => Setting::Usage(value != "0"),
        "ORCH_BIG_REPO_REMOTES" => Setting::Remotes(
            value
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()?,
        ),
        _ => Setting::Other,
    })
}

struct Config<'a> {
    path: &'a Path,
    table: toml::Table,
}

impl Config<'_> {
    fn invalid(&self, msg: &str) -> Error {
        Error::Refused(format!("{}: {msg}", self.path.display()))
    }

    fn get(&self, section: &str, key: &str) -> Option<&toml::Value> {
        self.table.get(section)?.get(key)
    }

    fn flag(&self, section: &str, key: &str, default: bool) -> Result<bool, Error> {
        let Some(v) = self.get(section, key) else {
            return Ok(default);
        };
        v.as_bool()
            .ok_or_else(|| self.invalid(&format!("{section}.{key} must be boolean")))
    }

    fn string(&self, section: &str, key: &str) -> Result<&str, Error> {
        let Some(v) = self.get(section, key) else {
            return Ok("");
        };
        v.as_str()
            .ok_or_else(|| self.invalid(&format!("{section}.{key} must be text")))
    }

    fn needs_update(&self) -> bool {
        let retired = [
            ("pr", "repos"),
            ("focus", "skip_architects"),
            ("audit", "git_watch_repos"),
            ("pr_tabs", "topics"),
            ("install", "radar_path"),
        ];
        self.get("statusline", "blocks").is_none()
            || retired.iter().any(|(s, k)| self.get(s, k).is_some())
    }

    fn values(&self) -> BTreeMap<String, String> {
        let keys = [
            ("herdr", "bin", "ORCH_HERDR_BIN"),
            ("herdr", "socket", "ORCH_HERDR_SOCKET"),
            ("watchers", "path", "ORCH_PATH"),
            ("legacy", "map_repo", "ORCH_LEGACY_MAP_REPO"),
            ("pr", "author", "ORCH_PR_AUTHOR"),
        ];
        keys.into_iter()
            .filter_map(|(section, key, name)| {
                let value = self.get(section, key)?.as_str()?;
                (!value.is_empty()).then(|| (name.into(), value.into()))
            })
            .collect()
    }
}

impl Settings {
    pub(crate) fn parse(path: PathBuf, text: &str) -> Result<Self, Error> {
        let table = text
            .parse::<toml::Table>()
            .map_err(|e| Error::Refused(format!("{}: {}", path.display(), e.message())))?;
        let config = Config { path: &path, table };
        if config.get("guard", "big_repo").is_some() {
            return Err(config.invalid("guard.big_repo is a repo setting"));
        }
        Ok(Self {
            repo: config
                .get("install", "repo_path")
                .and_then(toml::Value::as_str)
                .map(String::from),
            services: config.flag("watchers", "service", false)?,
            families: Families {
                usage: config.flag("herdr", "usage_auto_refresh", true)?,
                author: !config.string("pr", "author")?.is_empty(),
                legacy: !config.string("legacy", "map_repo")?.is_empty(),
            },
            update: config.needs_update(),
            herdr: herdr(config.string("install", "env")?)?,
            values: config.values(),
            path,
            ..Self::default()
        })
    }

    pub(crate) fn environment(&mut self, value: &str) -> Result<(), Error> {
        self.herdr = herdr(value)?;
        Ok(())
    }

    fn apply(&mut self, setting: Setting) {
        match setting {
            Setting::Repo(path) => self.repo = Some(path),
            Setting::Herdr(enabled) => self.herdr = enabled,
            Setting::Services(enabled) => self.services = enabled,
            Setting::Author(present) => self.families.author = present,
            Setting::Legacy(enabled) => self.families.legacy = enabled,
            Setting::Usage(enabled) => self.families.usage = enabled,
            Setting::Remotes(names) => self.snippets.extend(names),
            Setting::Other => (),
        }
    }

    pub(crate) fn migrate(&mut self, path: &Path, text: &str) -> Result<(), Error> {
        let settings = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| parse_line(path, line))
            .collect::<Result<Vec<_>, _>>()?;
        self.migration = Some(path.to_owned());
        self.update = true;
        for setting in settings {
            self.apply(setting);
        }
        Ok(())
    }

    fn backup_path(old: &Path, f: &Facts) -> PathBuf {
        let mut backup = old.with_extension("env.bak");
        let mut n = 0;
        while f.entries.contains_key(&backup) {
            n += 1;
            backup = old.with_extension(format!("env.bak.{n}"));
        }
        backup
    }

    pub(super) fn plan(&self, f: &Facts, out: &mut Vec<Action>) {
        if self.update {
            out.push(Action::Write(self.path.clone()));
        }
        let Some(old) = &self.migration else { return };
        out.extend(
            self.snippets
                .iter()
                .map(|repo| Action::Write(f.claude().join(repo.snippet()))),
        );
        out.push(Action::Move(old.clone(), Self::backup_path(old, f)));
    }
}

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
    pub(crate) disabled: std::collections::BTreeSet<&'static str>,
    pub(crate) services: bool,
    pub(crate) families: Families,
    pub(crate) placeholders: BTreeMap<String, String>,
    pub(crate) needs_write: bool,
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

enum Assignment {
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

fn assignment(raw: &str, home: &Path) -> Result<String, Error> {
    let invalid = || Error::Refused("unsupported shell expression in orchestration.env".into());
    let (word, tail) = match raw.chars().next() {
        Some(quote @ ('\'' | '"')) => raw[1..].split_once(quote).ok_or_else(invalid)?,
        _ => raw.split_at(raw.find(char::is_whitespace).unwrap_or(raw.len())),
    };
    let comment = tail.starts_with(char::is_whitespace) && tail.trim_start().starts_with('#');
    if !tail.is_empty() && !comment {
        return Err(invalid());
    }
    if raw.starts_with('\'') {
        return Ok(word.into());
    }
    if word.contains(['\\', '`'])
        || (!raw.starts_with('"') && word.contains([';', '|', '&', '<', '>', '"', '\'']))
    {
        return Err(invalid());
    }
    let suffix = word
        .strip_prefix("$HOME/")
        .or_else(|| word.strip_prefix("${HOME}/"));
    match suffix {
        Some(rest) if !rest.contains('$') => Ok(format!("{}/{rest}", home.display())),
        _ if matches!(word, "$HOME" | "${HOME}") => Ok(home.display().to_string()),
        _ if word.contains('$') => Err(invalid()),
        _ => Ok(word.into()),
    }
}

fn parse_line(path: &Path, line: &str, home: &Path) -> Result<Assignment, Error> {
    let (key, raw) = line
        .trim_start_matches("export ")
        .split_once('=')
        .ok_or_else(|| Error::Refused(format!("cannot convert {}", path.display())))?;
    let parsed = assignment(raw, home)?;
    let value = parsed.as_str();
    Ok(match key {
        "ORCH_REPO_PATH" => Assignment::Repo(value.into()),
        "ORCH_ENV" => Assignment::Herdr(herdr(value)?),
        "ORCH_WATCHERS_SERVICE" => Assignment::Services(value == "1"),
        "ORCH_PR_AUTHOR" => Assignment::Author(!value.is_empty()),
        "ORCH_LEGACY_MAP_REPO" => Assignment::Legacy(!value.is_empty()),
        "ORCH_HERDR_USAGE_AUTO_REFRESH" => Assignment::Usage(value != "0"),
        "ORCH_BIG_REPO_REMOTES" => Assignment::Remotes(
            value
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()?,
        ),
        _ => Assignment::Other,
    })
}

struct TomlSettings<'a> {
    path: &'a Path,
    table: toml::Table,
}

impl TomlSettings<'_> {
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

    fn disabled_popups(&self) -> Result<std::collections::BTreeSet<&'static str>, Error> {
        let mut disabled = std::collections::BTreeSet::new();
        for name in ["todo", "usage", "quota", "update"] {
            if !self.flag("herdr", &format!("{name}_popup"), true)? {
                disabled.insert(name);
            }
        }
        Ok(disabled)
    }

    fn validate_sections(&self) -> Result<(), Error> {
        const SECTIONS: &[&str] = &[
            "doctor",
            "statusline",
            "pr",
            "audit",
            "legacy",
            "heavy_slots",
            "providers",
            "models",
            "remote_control",
            "recycle",
            "install",
            "watchers",
            "herdr",
            "user_todo",
            "user_questions",
            "host",
            "alerts",
            "hog",
            "workers",
            "architects",
            "pr_tabs",
            "review",
            "focus",
            "pi",
        ];
        for (name, value) in &self.table {
            if !value.is_table() || !SECTIONS.contains(&name.as_str()) {
                return Err(self.invalid(&format!("unknown section: {name}")));
            }
        }
        Ok(())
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

    fn placeholders(&self) -> BTreeMap<String, String> {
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
        let config = TomlSettings { path: &path, table };
        if config.get("guard", "big_repo").is_some() {
            return Err(config.invalid("guard.big_repo is a repo setting"));
        }
        config.validate_sections()?;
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
            needs_write: config.needs_update(),
            disabled: config.disabled_popups()?,
            herdr: herdr(config.string("install", "env")?)?,
            placeholders: config.placeholders(),
            path,
            ..Self::default()
        })
    }

    pub(crate) fn environment(&mut self, value: &str) -> Result<(), Error> {
        self.herdr = herdr(value)?;
        Ok(())
    }

    fn apply(&mut self, setting: Assignment) {
        match setting {
            Assignment::Repo(path) => self.repo = Some(path),
            Assignment::Herdr(enabled) => self.herdr = enabled,
            Assignment::Services(enabled) => self.services = enabled,
            Assignment::Author(present) => self.families.author = present,
            Assignment::Legacy(enabled) => self.families.legacy = enabled,
            Assignment::Usage(enabled) => self.families.usage = enabled,
            Assignment::Remotes(names) => self.snippets.extend(names),
            Assignment::Other => (),
        }
    }

    pub(crate) fn migrate(&mut self, home: &Path, path: &Path, text: &str) -> Result<(), Error> {
        let settings = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| parse_line(path, line, home))
            .collect::<Result<Vec<_>, _>>()?;
        self.migration = Some(path.to_owned());
        self.needs_write = true;
        for setting in settings {
            self.apply(setting);
        }
        Ok(())
    }

    fn backup_path(old: &Path, facts: &Facts) -> PathBuf {
        let mut backup = old.with_extension("env.bak");
        let mut n = 0;
        while facts.entries.contains_key(&backup) {
            n += 1;
            backup = old.with_extension(format!("env.bak.{n}"));
        }
        backup
    }

    pub(crate) fn snippet_paths(&self, claude: &Path) -> Vec<PathBuf> {
        self.snippets
            .iter()
            .map(|repo| claude.join(repo.snippet()))
            .collect()
    }

    pub(super) fn plan(&self, facts: &Facts, out: &mut Vec<Action>) {
        if self.needs_write {
            out.push(Action::Write(self.path.clone()));
        }
        let Some(old) = &self.migration else { return };
        for path in self.snippet_paths(&facts.layout.claude()) {
            out.push(Action::Write(path));
        }
        out.push(Action::Move(old.clone(), Self::backup_path(old, facts)));
    }
}

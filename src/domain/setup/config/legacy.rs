use super::{Error, Settings, herdr};
use crate::domain::setup::{Action, Facts};
use std::{
    path::{Path, PathBuf},
    str::FromStr,
};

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
        PathBuf::from(format!("repo-snippets/{}.toml", self.0))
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

pub(super) fn assignment(raw: &str, home: &Path) -> Result<String, Error> {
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
    Ok(match super::renamed(key) {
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

impl Settings {
    fn apply(&mut self, setting: Assignment) {
        match setting {
            Assignment::Repo(path) => self.repo = Some(path),
            Assignment::Herdr(enabled) => self.herdr = enabled,
            Assignment::Services(enabled) => {
                self.services = Some(enabled);
            }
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

    pub(crate) fn snippet_paths(&self, root: &Path) -> Vec<PathBuf> {
        self.snippets
            .iter()
            .map(|repo| root.join(repo.snippet()))
            .collect()
    }

    pub(in crate::domain::setup) fn plan(&self, facts: &Facts, out: &mut Vec<Action>) {
        for path in self.conversions.keys() {
            facts.write_with_backup(path.clone(), out);
        }
        for path in self.snippet_paths(&facts.layout.orch) {
            out.push(Action::Write(path));
        }
        if self.needs_write {
            out.push(Action::Write(self.path.clone()));
        }
        let Some(old) = &self.migration else { return };
        out.push(Action::Move(old.clone(), Self::backup_path(old, facts)));
    }
}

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
    pub(super) fn snippet(&self) -> PathBuf {
        PathBuf::from(format!("repo-snippets/{}.toml", self.0))
    }
}

fn assignment(
    raw: &str,
    home: &Path,
    read: &impl Fn(&str) -> Option<String>,
) -> Result<String, Error> {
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
    if !word.contains('$') {
        return Ok(word.into());
    }
    expand(word, home, read)
}
fn expand(
    word: &str,
    home: &Path,
    read: &impl Fn(&str) -> Option<String>,
) -> Result<String, Error> {
    let invalid = || Error::Refused("unsupported variable in orchestration.env".into());
    let name = word.strip_prefix('$').ok_or_else(invalid)?;
    let (var, suffix) = name.split_at(name.find('/').unwrap_or(name.len()));
    let var = var
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(var);
    if suffix.contains('$')
        || var.is_empty()
        || !var.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(invalid());
    }
    let value = if var == "HOME" {
        home.display().to_string()
    } else {
        read(var).ok_or_else(invalid)?
    };
    Ok(value + suffix)
}

type Variables = std::collections::BTreeMap<String, String>;
fn parse(
    home: &Path,
    path: &Path,
    text: &str,
    read: impl Fn(&str) -> Option<String>,
) -> Result<Variables, Error> {
    let mut vars = Variables::new();
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .peekable();
    while let Some(line) = lines.next() {
        if line == "false" && lines.peek().is_none() {
            break;
        }
        if matches!(line.split_whitespace().next(), Some("exit" | "return")) {
            return Err(Error::Refused(format!(
                "{}: stops before its end",
                path.display()
            )));
        }
        let invalid = || Error::Refused(format!("{}: bash syntax error", path.display()));
        let (key, raw) = line
            .strip_prefix("export ")
            .unwrap_or(line)
            .split_once('=')
            .ok_or_else(invalid)?;
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(invalid());
        }
        let value = assignment(raw, home, &|name| {
            vars.get(name).cloned().or_else(|| read(name))
        })?;
        vars.insert(key.into(), value);
    }
    Ok(vars)
}

impl Settings {
    #[cfg(test)]
    pub(crate) fn migrate(&mut self, home: &Path, path: &Path, text: &str) -> Result<(), Error> {
        self.convert(home, path, text, |_| None)
    }

    pub(crate) fn convert(
        &mut self,
        home: &Path,
        path: &Path,
        text: &str,
        read: impl Fn(&str) -> Option<String>,
    ) -> Result<(), Error> {
        let mut vars = parse(home, path, text, read)?;
        let mut notices = super::conversion::rename(&mut vars);
        let snippets = super::conversion::layers(&vars, &mut notices)?;
        if let Some(value) = vars.get("ORCH_ENV") {
            self.herdr = herdr(value)?;
        }
        if let Some(value) = vars.get("ORCH_REPO_PATH") {
            self.repo = Some(value.clone());
        }
        if let Some(value) = vars.get("ORCH_WATCHERS_SERVICE") {
            self.services = Some(value == "1");
        }
        self.families.author = vars.get("ORCH_PR_AUTHOR").is_some_and(|v| !v.is_empty());
        self.families.legacy = vars
            .get("ORCH_LEGACY_MAP_REPO")
            .is_some_and(|v| !v.is_empty());
        self.families.usage = vars
            .get("ORCH_HERDR_USAGE_AUTO_REFRESH")
            .is_none_or(|v| v != "0");
        self.overrides(|key| vars.get(key).cloned())?;
        self.migration = Some(path.into());
        self.needs_write = true;
        self.snippets = snippets;
        self.legacy_values = vars;
        self.notices = notices;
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
        self.snippets.keys().map(|path| root.join(path)).collect()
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

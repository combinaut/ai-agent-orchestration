use super::{Action, Error, Facts};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) path: PathBuf,
    pub(crate) repo: Option<String>,
    pub(crate) herdr: bool,
    pub(crate) services: bool,
    pub(crate) families: Families,
    pub(crate) values: std::collections::BTreeMap<String, String>,
    pub(crate) update: bool,
    pub(crate) migration: Option<PathBuf>,
    pub(crate) snippets: Vec<PathBuf>,
}
#[derive(Default)]
pub(crate) struct Families {
    pub(crate) author: bool,
    pub(crate) usage: bool,
    pub(crate) legacy: bool,
}
impl Settings {
    pub(crate) fn parse(path: PathBuf, text: &str) -> Result<Self, Error> {
        let invalid = |msg: &str| Error::Refused(format!("{}: {msg}", path.display()));
        let table = text
            .parse::<toml::Table>()
            .map_err(|e| invalid(e.message()))?;
        let get = |section: &str, key: &str| table.get(section)?.get(key);
        let flag = |section: &str, key: &str, default: bool| match get(section, key) {
            None => Ok(default),
            Some(v) => v
                .as_bool()
                .ok_or_else(|| invalid(&format!("{section}.{key} must be boolean"))),
        };
        let string = |section: &str, key: &str| match get(section, key) {
            None => Ok(""),
            Some(v) => v
                .as_str()
                .ok_or_else(|| invalid(&format!("{section}.{key} must be text"))),
        };
        if get("guard", "big_repo").is_some() {
            return Err(invalid("guard.big_repo is a repo setting"));
        }
        let mut settings = Self {
            repo: get("install", "repo_path")
                .and_then(toml::Value::as_str)
                .map(String::from),
            services: flag("watchers", "service", false)?,
            families: Families {
                usage: flag("herdr", "usage_auto_refresh", true)?,
                author: !string("pr", "author")?.is_empty(),
                legacy: !string("legacy", "map_repo")?.is_empty(),
            },
            update: get("statusline", "blocks").is_none()
                || [
                    ("pr", "repos"),
                    ("focus", "skip_architects"),
                    ("audit", "git_watch_repos"),
                    ("pr_tabs", "topics"),
                    ("install", "radar_path"),
                ]
                .iter()
                .any(|(s, k)| get(s, k).is_some()),
            ..Self::default()
        };
        settings.environment(string("install", "env")?)?;
        for (section, key, name) in [
            ("herdr", "bin", "ORCH_HERDR_BIN"),
            ("herdr", "socket", "ORCH_HERDR_SOCKET"),
            ("watchers", "path", "ORCH_PATH"),
            ("legacy", "map_repo", "ORCH_LEGACY_MAP_REPO"),
            ("pr", "author", "ORCH_PR_AUTHOR"),
        ] {
            if let Some(value) = get(section, key)
                .and_then(toml::Value::as_str)
                .filter(|s| !s.is_empty())
            {
                settings.values.insert(name.into(), value.into());
            }
        }
        settings.path = path;
        Ok(settings)
    }
    pub(crate) fn environment(&mut self, value: &str) -> Result<(), Error> {
        self.herdr = match value {
            "herdr" | "" => true,
            "none" => false,
            _ => return Err(Error::Refused(format!("unknown env: {value}"))),
        };
        Ok(())
    }
    pub(crate) fn migrate(&mut self, path: &Path, text: &str) -> Result<(), Error> {
        self.migration = Some(path.to_owned());
        self.update = true;
        for line in text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#'))
        {
            let (name, raw) = line
                .trim_start_matches("export ")
                .split_once('=')
                .ok_or_else(|| Error::Refused(format!("cannot convert {}", path.display())))?;
            let value = raw.trim_matches(['\'', '"']);
            match name {
                "ORCH_REPO_PATH" => self.repo = Some(value.into()),
                "ORCH_ENV" => self.environment(value)?,
                "ORCH_WATCHERS_SERVICE" => self.services = value == "1",
                "ORCH_PR_AUTHOR" => self.families.author = !value.is_empty(),
                "ORCH_LEGACY_MAP_REPO" => self.families.legacy = !value.is_empty(),
                "ORCH_HERDR_USAGE_AUTO_REFRESH" => self.families.usage = value != "0",
                "ORCH_BIG_REPO_REMOTES" => {
                    for repo in value.split_whitespace() {
                        if repo.split('/').count() != 2
                            || repo.split('/').any(|s| matches!(s, "" | "." | ".."))
                        {
                            return Err(Error::Refused("invalid repo name".into()));
                        }
                        self.snippets.push(PathBuf::from(format!(
                            "orchestration-repo-snippets/{repo}.toml"
                        )));
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
    pub(super) fn plan(&self, f: &Facts, out: &mut Vec<Action>) {
        if self.update {
            out.push(Action::Write(self.path.clone()));
        }
        if let Some(old) = &self.migration {
            out.extend(
                self.snippets
                    .iter()
                    .map(|p| Action::Write(f.claude().join(p))),
            );
            let mut backup = old.with_extension("env.bak");
            let mut n = 0;
            while f.entries.contains_key(&backup) {
                n += 1;
                backup = old.with_extension(format!("env.bak.{n}"));
            }
            out.push(Action::Move(old.clone(), backup));
        }
    }
}

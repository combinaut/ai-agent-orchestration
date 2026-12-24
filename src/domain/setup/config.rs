use super::Error;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
mod repo;
pub(crate) use repo::{Conversion, convert};
mod document;
mod legacy;
pub(crate) use document::prepare;
mod conversion;
const RETIRED: [(&str, &str); 6] = [
    ("pr", "repos"),
    ("focus", "skip_architects"),
    ("audit", "git_watch_repos"),
    ("pr_tabs", "topics"),
    ("install", "radar_path"),
    ("watchers", "python3"),
];

#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) path: PathBuf,
    pub(crate) repo: Option<String>,
    pub(crate) herdr: bool,
    pub(crate) hooks: Vec<super::HerdrHook>,
    pub(crate) disabled: std::collections::BTreeSet<&'static str>,
    pub(crate) services: Option<bool>,
    pub(crate) families: Families,
    pub(crate) placeholders: BTreeMap<String, String>,
    pub(crate) needs_write: bool,
    pub(crate) migration: Option<PathBuf>,
    pub(crate) snippets: BTreeMap<PathBuf, String>,
    pub(crate) originals: BTreeMap<PathBuf, Option<String>>,
    pub(crate) legacy_values: BTreeMap<String, String>,
    pub(crate) notices: Vec<String>,
    pub(crate) watched: Vec<String>,
    pub(crate) conversions: BTreeMap<PathBuf, Conversion>,
}
#[derive(Default)]
pub(crate) struct Families {
    pub(crate) author: bool,
    pub(crate) usage: bool,
    pub(crate) legacy: bool,
}
fn herdr(value: &str) -> Result<bool, Error> {
    match value {
        "herdr" | "" => Ok(true),
        "none" => Ok(false),
        _ => Err(Error::Refused(format!("unknown env: {value}"))),
    }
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
    fn enabled(&self, provider: &str) -> bool {
        self.get("providers", "enabled")
            .and_then(toml::Value::as_array)
            .is_none_or(|providers| {
                providers.is_empty() || providers.iter().any(|p| p.as_str() == Some(provider))
            })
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
    fn watched(&self) -> Vec<String> {
        self.get("audit", "git_watch_repos")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect()
    }
    fn needs_update(&self) -> bool {
        self.get("statusline", "blocks").is_none()
            || RETIRED.iter().any(|(s, k)| self.get(s, k).is_some())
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
    pub(crate) fn services_enabled(&self) -> bool {
        self.services.unwrap_or(true)
    }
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
            services: config
                .get("watchers", "service")
                .map(|_| config.flag("watchers", "service", false))
                .transpose()?,
            families: Families {
                usage: config.flag("herdr", "usage_auto_refresh", true)?,
                author: !config.string("pr", "author")?.is_empty(),
                legacy: !config.string("legacy", "map_repo")?.is_empty(),
            },
            needs_write: config.needs_update(),
            watched: config.watched(),
            disabled: config.disabled_popups()?,
            herdr: herdr(config.string("install", "env")?)?,
            hooks: super::HerdrHook::ALL
                .into_iter()
                .filter(|h| config.enabled(h.provider()))
                .collect(),
            placeholders: config.placeholders(),
            path,
            ..Self::default()
        })
    }
    pub(crate) fn environment(&mut self, value: &str) -> Result<(), Error> {
        self.herdr = herdr(value)?;
        Ok(())
    }
}

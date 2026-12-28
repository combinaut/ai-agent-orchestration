use super::{Context, Error, Exec, Finding, Result, Value, files, read, variable};
use crate::domain::{doctor::models::Catalog, settings};
use regex::Regex;
use std::path::PathBuf;

impl Context {
    pub(super) fn catalog(&self, family: &str) -> Result<Finding> {
        let mut catalog = match family {
            "codex" => self.codex_catalog()?,
            "claude" => self.claude()?,
            _ => self.list(family)?,
        };
        let exports = settings::exports(|k| std::env::var(k).ok());
        catalog
            .advise(family, &self.values, &exports)
            .ok_or(Error::Invalid)
    }
    fn codex_catalog(&self) -> Result<Catalog> {
        let cache = read(&self.codex.join("models_cache.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
        if let Some(cache) = cache {
            let version = cache["client_version"].as_str().filter(|s| !s.is_empty());
            let current = version.is_none()
                || self
                    .run(Exec::cmd("codex").arg("--version"))?
                    .split_whitespace()
                    .last()
                    == version;
            if current
                && let Ok(catalog) = codex(&cache)
                && !catalog.ids.is_empty()
            {
                return Ok(catalog);
            }
        }
        let list = self.run(Exec::cmd("codex").args(["debug", "models"]))?;
        codex(&serde_json::from_str(&list)?)
    }
    fn claude(&self) -> Result<Catalog> {
        let dir =
            variable("CLAUDE_CONFIG_DIR").map_or_else(|| self.home.join(".claude"), PathBuf::from);
        let path = files(&dir.join("cache/model-catalog"))?
            .into_iter()
            .filter(|p| p.to_string_lossy().ends_with("-cc.json"))
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
            .ok_or(Error::Invalid)?;
        let data: Value = serde_json::from_str(&read(&path)?)?;
        let cfg = &data["catalog"]["config"];
        let mut ids: Vec<_> = cfg["models"]
            .as_array()
            .ok_or(Error::Invalid)?
            .iter()
            .filter_map(|m| m["id"].as_str().map(str::to_owned))
            .collect();
        if let Some(aliases) = cfg["provider_alias_targets"].as_object() {
            let names: Vec<_> = aliases
                .iter()
                .filter(|(_, v)| ids.iter().any(|s| v["default"] == *s))
                .map(|(k, _)| k.clone())
                .collect();
            ids.extend(names);
        }
        Ok(Catalog {
            ids,
            ..Catalog::default()
        })
    }
    fn list(&self, family: &str) -> Result<Catalog> {
        let cmd = match family {
            "pi" => Exec::cmd("pi").arg("--list-models"),
            "gemini" => Exec::cmd("agy")
                .arg("models")
                .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true"),
            _ => Exec::cmd("cursor-agent").arg("--list-models"),
        };
        let pattern = Regex::new(r"^\s*([\w./-]+)\s+[-–]").map_err(|_| Error::Invalid)?;
        let ids = self
            .run(cmd)?
            .lines()
            .filter_map(|s| match family {
                "pi" => pi(s),
                "gemini" => s.split_once('\t').map(|(id, _)| id.into()),
                _ => pattern.captures(s).map(|c| c[1].into()),
            })
            .collect();
        Ok(Catalog {
            ids,
            ..Catalog::default()
        })
    }
}
fn pi(line: &str) -> Option<String> {
    let mut fields = line.split_whitespace();
    let provider = fields.next()?;
    if provider.eq_ignore_ascii_case("provider") {
        return None;
    }
    Some(format!("{provider}/{}", fields.next()?))
}
fn codex(cache: &Value) -> Result<Catalog> {
    let mut catalog = Catalog::default();
    for row in cache["models"].as_array().ok_or(Error::Invalid)? {
        let id = row["slug"].as_str().ok_or(Error::Invalid)?;
        if row["visibility"] == "list" {
            catalog.ids.push(id.into());
        }
        if let Some(p) = row["upgrade"]["model"].as_str() {
            catalog.upgrades.insert(id.into(), p.into());
        }
    }
    Ok(catalog)
}

pub(super) fn model_hint(family: &str) -> &'static str {
    match family {
        "codex" => "Sign in to Codex and reopen it to refresh its model list.",
        "claude" => "Open Claude Code and run /model to refresh the catalog.",
        "pi" => "Open Pi and configure a model provider.",
        "gemini" => "Sign in to Antigravity and reopen it to refresh its model list.",
        _ => "Sign in to Cursor and reopen it to refresh its model list.",
    }
}

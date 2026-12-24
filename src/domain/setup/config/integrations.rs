use super::{BTreeMap, Error, Path, Settings, TomlSettings};
use crate::domain::{settings, setup::HerdrHook};

impl TomlSettings<'_> {
    pub(super) fn enabled(&self, provider: &str) -> bool {
        if let Some(providers) = self
            .get("providers", "enabled")
            .and_then(toml::Value::as_array)
            && !providers.is_empty()
        {
            return providers.iter().any(|p| p.as_str() == Some(provider));
        }
        provider != "codex"
            || !["codex_worker", "codex_smart"]
                .iter()
                .all(|k| self.get("models", k).and_then(toml::Value::as_str) == Some(""))
    }
}

impl Settings {
    pub(crate) fn overrides(&mut self, read: impl Fn(&str) -> Option<String>) -> Result<(), Error> {
        if let Some(value) = read("ORCH_PROVIDERS") {
            self.hooks = HerdrHook::ALL
                .into_iter()
                .filter(|h| value.is_empty() || value.split(',').any(|p| p == h.provider()))
                .collect();
        }
        for name in ["todo", "usage", "update", "quota"] {
            let key = format!("ORCH_HERDR_{}_POPUP", name.to_ascii_uppercase());
            match read(&key).as_deref() {
                Some("0") => {
                    self.disabled.insert(name);
                }
                Some("1") => {
                    self.disabled.remove(name);
                }
                None => (),
                _ => return Err(Error::Refused(format!("{key} must be 0 or 1"))),
            }
        }
        Ok(())
    }
}

pub(super) fn placeholders(
    config: &TomlSettings<'_>,
    text: &str,
    home: &Path,
) -> Result<BTreeMap<String, String>, Error> {
    let keys = [
        ("herdr", "bin", "ORCH_HERDR_BIN"),
        ("herdr", "socket", "ORCH_HERDR_SOCKET"),
        ("watchers", "path", "ORCH_PATH"),
        ("legacy", "map_repo", "ORCH_LEGACY_MAP_REPO"),
        ("pr", "author", "ORCH_PR_AUTHOR"),
    ];
    let doc = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| config.invalid(&e.to_string()))?;
    let text = keys
        .iter()
        .filter_map(|(section, key, _)| {
            let value = doc.get(section)?.get(key)?.as_value()?;
            Some(format!("{section}.{key} = {value}\n"))
        })
        .collect::<String>();
    let home = &home.to_string_lossy();
    let layer =
        settings::Layer::parse(config.path.display().to_string(), &text, home, &mut vec![])?;
    let values = settings::resolve(home, &settings::Values::new(), &layer);
    Ok(keys
        .into_iter()
        .filter(|(_, _, key)| !values[key].is_empty())
        .map(|(_, _, key)| (key.into(), values[key].clone()))
        .collect())
}

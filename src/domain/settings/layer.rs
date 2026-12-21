use super::diagnostic::diagnostic;
use super::{Error, Result, Values, schema::settings, validate};
use toml::de::{DeTable, DeValue};

pub(crate) struct Layer {
    pub(super) label: String,
    pub(super) values: Values,
    pub(crate) warnings: Vec<String>,
}

impl Layer {
    pub(crate) fn parse(
        label: String,
        text: &str,
        home: &str,
        warnings: &mut Vec<String>,
    ) -> Result<Self> {
        if text.starts_with('\u{feff}') {
            return Err(Error(format!(
                "{label}: invalid TOML: Invalid statement (at line 1, column 1)"
            )));
        }
        let data = DeTable::parse(text)
            .map_err(|e| Error(format!("{label}: invalid TOML: {}", diagnostic(text, &e))))?;
        let mut layer = Self {
            label,
            values: Values::new(),
            warnings: vec![],
        };
        for (table, entries) in data.into_inner() {
            let table = table.into_inner();
            let DeValue::Table(fields) = entries.into_inner() else {
                return Err(Error(format!(
                    "{}: {table}: unknown key (settings live in tables such as [pr] or [watchers])",
                    layer.label
                )));
            };
            layer.table(&table, fields, home, warnings)?;
        }
        Ok(layer)
    }

    fn table(
        &mut self,
        table: &str,
        fields: DeTable<'_>,
        home: &str,
        warnings: &mut Vec<String>,
    ) -> Result<()> {
        for (name, value) in fields {
            let key = format!("{table}.{name}");
            let label = format!("{}: {key}", self.label);
            if let Some(message) = ignored(&key, &label) {
                warnings.push(message.clone());
                self.warnings.push(message);
                continue;
            }
            if key == "herdr.settings_popup" {
                continue;
            }
            let (env, parsed) =
                entry(&key, value.get_ref(), home).map_err(|e| Error(format!("{label}: {e}")))?;
            self.values.insert(env, parsed);
        }
        Ok(())
    }
}

fn entry(
    key: &str,
    value: &DeValue<'_>,
    home: &str,
) -> std::result::Result<(&'static str, String), String> {
    let Some(setting) = settings().find(|s| s.key == key) else {
        let replacement = match key {
            "legacy.extra_pattern" => "[[legacy.rules]]",
            "legacy.exempt_paths" => "legacy.exempt",
            _ => return Err("unknown key".into()),
        };
        return Err(format!(
            "was removed; run install.sh to convert it to {replacement}"
        ));
    };
    if !setting.global() {
        return Err("is a repo setting; set it in a repo's .orchestration.toml or .orchestration.local.toml".into());
    }
    Ok((setting.env, validate::value(setting, value, home)?))
}

fn ignored(key: &str, label: &str) -> Option<String> {
    let reason = match key {
        "install.radar_path" => "Radar integration retired",
        "pr.repos" | "audit.git_watch_repos" | "focus.skip_architects" => {
            "repos and architects come from the open work"
        }
        _ => return None,
    };
    Some(format!(
        "{label}: not read ({reason}). Run install.sh to drop it"
    ))
}

pub(crate) fn committed(label: &str, text: &str) -> Result<Values> {
    let data = DeTable::parse(text)
        .map_err(|e| Error(format!("{label}: invalid TOML: {}", diagnostic(text, &e))))?;
    let mut values = Values::new();
    for (table, entries) in data.into_inner() {
        let DeValue::Table(fields) = entries.into_inner() else {
            return Err(Error(format!("{label}: {table}: unknown key")));
        };
        repo_table(label, table.get_ref(), fields, &mut values)?;
    }
    Ok(values)
}
fn repo_table(label: &str, table: &str, fields: DeTable<'_>, values: &mut Values) -> Result<()> {
    use super::schema::Scope;
    for (name, value) in fields {
        let key = format!("{table}.{name}");
        let Some(setting) = settings().find(|s| s.key == key) else {
            return Err(Error(format!("{label}: {key}: unknown key")));
        };
        if !matches!(setting.scope, Scope::Repo | Scope::Shared) {
            return Err(Error(format!("{label}: {key}: not a repo setting")));
        }
        if key == "legacy.rules" && matches!(value.get_ref(), DeValue::Array(_)) {
            continue;
        }
        let parsed = validate::value(setting, value.get_ref(), "")
            .map_err(|e| Error(format!("{label}: {key}: {e}")))?;
        values.insert(setting.env, parsed);
    }
    Ok(())
}

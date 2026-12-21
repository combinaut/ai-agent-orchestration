use super::diagnostic::diagnostic;
use super::{
    Error, Result, Values,
    schema::{Scope, settings},
    validate,
};
use toml::{
    Spanned,
    de::{DeTable, DeValue},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Global,
    Committed,
    Personal,
}

pub(crate) struct Layer {
    pub(super) label: String,
    pub(super) values: Values,
    pub(crate) warnings: Vec<String>,
}

impl Layer {
    pub(crate) fn parse(
        label: String,
        text: &str,
        source: Source,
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
            layer.table(&table, fields, source, home, warnings)?;
        }
        if source == Source::Committed {
            layer.exclude_personal(warnings);
        }
        Ok(layer)
    }

    fn exclude_personal(&mut self, warnings: &mut Vec<String>) {
        for s in settings().filter(|s| s.scope == Scope::Personal) {
            if self.values.remove(s.env).is_some() {
                warnings.push(format!(
                    "{}: {}: not read from a committed file; set it in .orchestration.local.toml",
                    self.label, s.key
                ));
            }
        }
    }

    fn table(
        &mut self,
        table: &str,
        fields: DeTable<'_>,
        source: Source,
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
                entry(&key, value, source, home).map_err(|e| Error(format!("{label}: {e}")))?;
            self.values.insert(env, parsed);
        }
        Ok(())
    }
}

fn entry(
    key: &str,
    value: Spanned<DeValue<'_>>,
    source: Source,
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
    if source == Source::Global && !setting.global() {
        return Err("is a repo setting; set it in a repo's .orchestration.toml or .orchestration.local.toml".into());
    }
    if source != Source::Global && setting.scope == Scope::Global {
        return Err(
            "is a global setting; set it in the global ~/.claude/orchestration.toml".into(),
        );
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

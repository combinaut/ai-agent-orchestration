pub(crate) mod edit;
pub(crate) use lists::{BLOCKS, EFFORTS, PROVIDERS, STAYS, TIERS};
pub(crate) use schema::{Kind, Setting, settings};
mod catalog;
mod diagnostic;
mod layer;
mod lists;
mod models;
mod quota;
pub(crate) mod schema;
mod validate;
pub(crate) mod value;

pub(crate) use layer::{Layer, committed};
use std::collections::BTreeMap;
use std::fmt;

pub(crate) type Values = BTreeMap<&'static str, String>;
pub(crate) type Result<T> = std::result::Result<T, Error>;

/// A settings file or exported value could not be resolved.
#[derive(Debug)]
pub struct Error(pub(crate) String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

impl Error {
    pub(crate) const STATUS: u8 = 2;
}

pub(crate) fn exports(read: impl Fn(&str) -> Option<String>) -> Values {
    settings()
        .filter_map(|s| read(s.env).map(|v| (s.env, v)))
        .collect()
}

pub(crate) fn check_exports(env: &Values) -> Result<()> {
    crate::domain::agents::name_format::NameFormat::settings(env)?;
    for s in settings() {
        let Some(value) = env.get(s.env) else {
            continue;
        };
        let label = if s.kind == schema::Kind::Reasoning {
            s.env.into()
        } else {
            format!("{} ({})", s.key, s.env)
        };
        validate::text(s.kind, value).map_err(|e| Error(format!("{label}: {e}")))?;
    }
    Ok(())
}

pub(crate) fn resolve(home: &str, env: &Values, file: &Layer) -> Values {
    settings()
        .filter(|s| s.global())
        .map(|s| {
            let value = env.get(s.env).or_else(|| file.values.get(s.env));
            (s.env, value.cloned().unwrap_or_else(|| s.fallback(home)))
        })
        .collect()
}

fn warn_finalize(values: &Values, env: &Values, file: &Layer, warnings: &mut Vec<String>) {
    const KEY: &str = "ORCH_REVIEW_FINALIZE_COMMANDS";
    let source = if env.contains_key(KEY) {
        Some(KEY)
    } else {
        file.values.contains_key(KEY).then_some(file.label.as_str())
    };
    let Some(source) = source else { return };
    let commands = &values[KEY];
    let names: Vec<_> = commands
        .split('|')
        .filter_map(|c| c.split_whitespace().next())
        .collect();
    if names.contains(&"/finalize-sweep")
        || !names
            .iter()
            .any(|n| matches!(*n, "/finalize-change-footprint" | "/finalize-code-comments"))
    {
        return;
    }
    warnings.push(format!(
        "{source} sets review.finalize_commands to {}; /finalize-sweep replaces \
         /finalize-change-footprint and /finalize-code-comments",
        commands.replace('|', " ")
    ));
}

pub(crate) fn automatic_providers(env: &Values, file: &Layer) -> bool {
    env.get("ORCH_PROVIDERS")
        .or_else(|| file.values.get("ORCH_PROVIDERS"))
        .is_none_or(String::is_empty)
}

pub(crate) fn normalized(
    home: &str,
    env: &Values,
    file: &Layer,
    warnings: &mut Vec<String>,
) -> Result<Values> {
    let mut values = resolved(home, env, file, warnings)?;
    models::inherit(&mut values);
    Ok(values)
}

pub(crate) fn print(
    home: &str,
    env: &Values,
    file: &Layer,
    state: &str,
    now: f64,
    warnings: &mut Vec<String>,
) -> Result<String> {
    let values = normalized(home, env, file, warnings)?;
    warn_finalize(&values, env, file, warnings);
    let mut output = String::new();
    for s in settings().filter(|s| s.global()) {
        let value = &values[s.env];
        output.push_str(s.env);
        output.push('=');
        output.push_str(value);
        output.push('\n');
    }
    output.push_str(&quota::lines(state, now));
    Ok(output)
}

#[cfg(test)]
mod tests;

pub(crate) trait Store {
    fn status_interval(&self) -> Option<u64>;
    fn path(&self) -> &std::path::Path;
    fn edit(&self) -> Result<()>;
    fn reload(&self, draft: &mut edit::Draft) -> Result<()>;
    fn check_save(&self, draft: &edit::Draft) -> Result<()>;
    fn save(&self, draft: &mut edit::Draft) -> Result<&'static str>;
}

fn unknown_key(key: &str, scope: schema::Scope) -> String {
    let replacement = match key {
        "legacy.extra_pattern" => "[[legacy.rules]]",
        "legacy.exempt_paths" => "legacy.exempt",
        _ => return "unknown key".into(),
    };
    if scope == schema::Scope::Repo {
        return match key {
            "legacy.extra_pattern" => "was removed. Replace it by hand with [[legacy.rules]] using kind = \"LEGACY\", pattern = your old regex and paths = [\"**\"]".into(),
            _ => format!("was removed. Rename it to {replacement} by hand and keep the same list"),
        };
    }
    if scope == schema::Scope::Global {
        return format!(
            "was removed; run orch setup to comment it out and print {replacement} for .orchestration.local.toml"
        );
    }
    format!("was removed; run orch setup to convert it to {replacement}")
}

mod repo;

pub(crate) use repo::{repo, resolved_repo};

pub(crate) fn resolved(
    home: &str,
    env: &Values,
    file: &Layer,
    warnings: &mut Vec<String>,
) -> Result<Values> {
    let mut values = resolve(home, env, file);
    models::normalize(&mut values, warnings)?;
    for s in settings().filter(|s| s.global()) {
        let value = &values[s.env];
        if value.chars().any(|c| c.is_ascii_control() && c != '\t') {
            return Err(Error(format!(
                "{}: the value contains a control character; one setting must stay on one line",
                s.env
            )));
        }
    }
    Ok(values)
}
pub(crate) use quota::avoidance;
pub(crate) use validate::quoted;

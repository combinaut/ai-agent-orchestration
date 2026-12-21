mod catalog;
mod diagnostic;
mod layer;
mod lists;
mod models;
mod quota;
mod schema;
mod validate;

pub(crate) use layer::{Layer, Source};
use schema::settings;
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

pub(crate) fn resolve(
    home: &str,
    env: &Values,
    layers: &[Layer],
    repo: bool,
    warnings: &mut Vec<String>,
) -> Values {
    let result: Values = settings()
        .filter(|s| if repo { s.repo() } else { s.global() })
        .map(|s| {
            let value = env.get(s.env).or_else(|| {
                layers
                    .iter()
                    .rev()
                    .find_map(|layer| layer.values.get(s.env))
            });
            (s.env, value.cloned().unwrap_or_else(|| s.fallback(home)))
        })
        .collect();
    if repo {
        warn_finalize(&result, env, layers, warnings);
    }
    result
}

fn warn_finalize(values: &Values, env: &Values, layers: &[Layer], warnings: &mut Vec<String>) {
    const KEY: &str = "ORCH_REVIEW_FINALIZE_COMMANDS";
    let source = if env.contains_key(KEY) {
        Some(KEY)
    } else {
        layers
            .iter()
            .rev()
            .find(|l| l.values.contains_key(KEY))
            .map(|l| l.label.as_str())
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
    warnings.push(format!("{source} sets review.finalize_commands to {}; /finalize-sweep replaces /finalize-change-footprint and /finalize-code-comments",commands.replace('|'," ")));
}

pub(crate) fn print(
    home: &str,
    env: &Values,
    file: Layer,
    state: &str,
    now: f64,
    warnings: &mut Vec<String>,
) -> Result<String> {
    let layers = [file];
    let mut values = resolve(home, env, &layers, false, warnings);
    models::normalize(&mut values, warnings)?;
    if !env.contains_key("ORCH_REVIEW_FINALIZE_COMMANDS") {
        warnings.extend(layers[0].warnings.clone());
    }
    warn_finalize(&values, env, &layers, warnings);
    let mut output = String::new();
    for s in settings().filter(|s| s.global()) {
        let value = &values[s.env];
        if value.chars().any(|c| c.is_ascii_control() && c != '\t') {
            return Err(Error(format!(
                "{}: the value contains a control character; one setting must stay on one line",
                s.env
            )));
        }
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

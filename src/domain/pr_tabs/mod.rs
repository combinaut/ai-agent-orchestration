mod graphql;
pub(crate) mod panes;
mod settings;

pub(crate) use graphql::Graphql;
use serde_json::{Value, json};

pub(crate) type Result<T> = std::result::Result<T, String>;

pub(crate) trait Backend {
    fn graphql(&self, query: Graphql) -> Result<(Value, String)>;
    fn owners(&self) -> Value;
    fn settings(&self) -> Result<crate::domain::settings::Values>;
    fn panes(&self, keys: &[String]) -> Result<Value>;
    fn focus(&self, key: &str) -> Result<Value>;
}

pub(crate) fn reply(request: &Value, backend: &impl Backend) -> Value {
    let result = match request["type"].as_str() {
        Some("settings") => backend
            .settings()
            .and_then(|values| settings::reply(&values)),
        Some("states") => graphql::states(request, backend),
        Some("search") => graphql::search(request, backend),
        Some("repoNumbers") => graphql::repo_numbers(request, backend),
        Some("panes") => panes::keys(request).and_then(|keys| backend.panes(&keys)),
        Some("focusPane") => panes::key(request, "").and_then(|key| backend.focus(&key)),
        _ => Err(format!("unknown request type: {}", repr(&request["type"]))),
    };
    result.unwrap_or_else(|message| error(&message))
}

pub(crate) fn error(message: &str) -> Value {
    json!({"ok": false, "error": message})
}

pub(crate) fn python_string(value: &Value) -> String {
    value.as_str().map_or_else(|| repr(value), str::to_owned)
}

fn repr(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(v) => if *v { "True" } else { "False" }.into(),
        Value::String(s) => quoted(s),
        Value::Array(items) => format!(
            "[{}]",
            items.iter().map(repr).collect::<Vec<_>>().join(", ")
        ),
        Value::Object(items) => format!(
            "{{{}}}",
            items
                .iter()
                .map(|(k, v)| { format!("{}: {}", repr(&Value::String(k.clone())), repr(v)) })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Number(_) => value.to_string(),
    }
}

fn quoted(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut result = quote.to_string();
    for ch in s.chars() {
        if ch == quote || ch == '\\' {
            result.push('\\');
        }
        if ch.is_control() {
            result.extend(ch.escape_default());
        } else {
            result.push(ch);
        }
    }
    result.push(quote);
    result
}

fn name(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

fn owner(value: &str) -> bool {
    (1..=39).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(crate) fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn list<'a>(value: &'a Value, limit: usize, label: &str, item: &str) -> Result<&'a [Value]> {
    value
        .as_array()
        .filter(|rows| (1..=limit).contains(&rows.len()))
        .map(Vec::as_slice)
        .ok_or_else(|| format!("{label} must list 1 to {limit} {item}"))
}

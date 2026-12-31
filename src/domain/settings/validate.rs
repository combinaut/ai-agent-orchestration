use super::{
    lists,
    schema::{Kind, Setting},
};
use toml::de::{DeInteger, DeValue as Value};

pub(crate) fn quoted(value: &str) -> String {
    crate::domain::json::ascii_json(&serde_json::Value::String(value.into()), usize::MAX)
}

pub(super) fn text(kind: Kind, value: &str) -> Result<(), String> {
    if kind == Kind::Reasoning
        && (value.is_empty() || !value.bytes().all(|b| b.is_ascii_lowercase()))
    {
        return Err("must be one lowercase word, such as low, medium or high".into());
    }
    if kind == Kind::Effort && !value.is_empty() && !lists::EFFORTS.contains(&value) {
        return Err(format!(
            "unknown value {}; known: empty, {}",
            quoted(value),
            lists::EFFORTS.join(", ")
        ));
    }
    if kind == Kind::Stay && !lists::STAYS.contains(&value) {
        return Err(format!(
            "unknown value {}; known: {}",
            quoted(value),
            lists::STAYS.join(", ")
        ));
    }
    Ok(())
}

fn actual(v: &Value) -> &'static str {
    match v {
        Value::Boolean(_) => "bool",
        Value::Float(_) => "float",
        Value::Integer(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Table(_) => "dict",
        Value::Datetime(d) if d.date.is_none() => "time",
        Value::Datetime(d) if d.time.is_none() => "date",
        Value::Datetime(_) => "datetime",
    }
}

fn expected(kind: Kind) -> &'static str {
    match kind {
        Kind::Text | Kind::Path | Kind::Effort | Kind::Reasoning | Kind::Stay => "a string",
        Kind::Boolean => "true or false",
        Kind::Integer => "an integer",
        Kind::Number => "a number",
        Kind::Rules => "an array of tables",
        _ => "a list of strings",
    }
}

fn nul(value: &Value) -> bool {
    match value {
        Value::String(s) => s.contains('\0'),
        Value::Array(items) => items.iter().any(|item| nul(item.get_ref())),
        Value::Table(map) => map
            .iter()
            .any(|(k, v)| k.get_ref().contains('\0') || nul(v.get_ref())),
        _ => false,
    }
}

fn float(value: f64) -> String {
    if value.is_nan() {
        return "nan".into();
    }
    let raw = format!("{value:?}");
    let Some((base, exp)) = raw.split_once('e') else {
        return raw;
    };
    format!("{base}e{:+03}", exp.parse::<i32>().unwrap_or_default())
}

fn checked(v: &Value) -> Result<(), String> {
    if nul(v) {
        Err("contains a NUL character".into())
    } else {
        Ok(())
    }
}

fn integer(n: &DeInteger) -> Result<String, String> {
    let digits = n.as_str();
    if digits == "-0" {
        return Ok("0".into());
    }
    if n.radix() == 10 {
        return Ok(digits.trim_start_matches('+').into());
    }
    u128::from_str_radix(digits, n.radix())
        .map(|n| n.to_string())
        .map_err(|e| e.to_string())
}

pub(super) fn value(setting: &Setting, v: &Value, home: &str) -> Result<String, String> {
    let kind = setting.kind;
    let mismatch = || format!("must be {}, got {}", expected(kind), actual(v));
    match (kind, v) {
        (Kind::Rules, Value::Array(items))
            if items.iter().all(|v| matches!(v.get_ref(), Value::Table(_))) =>
        {
            checked(v)?;
            Ok(String::new())
        }
        (Kind::Boolean, Value::Boolean(b)) => Ok(u8::from(*b).to_string()),
        (Kind::Number | Kind::Integer, Value::Integer(n)) => integer(n),
        (Kind::Number, Value::Float(n)) => n.as_str().parse().map(float).map_err(|_| mismatch()),
        (
            Kind::Text | Kind::Path | Kind::Effort | Kind::Reasoning | Kind::Stay,
            Value::String(s),
        ) => {
            checked(v)?;
            text(kind, s)?;
            Ok(setting.expand(s, home))
        }
        (
            Kind::List(_) | Kind::Paths | Kind::Providers | Kind::Tiers | Kind::Blocks,
            Value::Array(items),
        ) => {
            let strings = items
                .iter()
                .map(|item| item.get_ref().as_str())
                .collect::<Option<Vec<_>>>()
                .ok_or_else(mismatch)?;
            checked(v)?;
            lists::joined(setting, &strings, home)
        }
        _ => Err(mismatch()),
    }
}

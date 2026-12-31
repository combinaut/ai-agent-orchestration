use std::{env, fs, io, path::Path};
use toml::Value;

pub(super) fn big(main: &Path, root: &Path) -> Result<bool, String> {
    let mut value = false;
    load(root, ".orchestration.toml", &mut value)?;
    if main != root {
        load(main, ".orchestration.local.toml", &mut value)?;
    }
    load(root, ".orchestration.local.toml", &mut value)?;
    Ok(env::var("ORCH_BIG_REPO").map_or(value, |s| s == "1"))
}
fn load(dir: &Path, name: &str, value: &mut bool) -> Result<(), String> {
    let path = dir.join(name);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: cannot read: {e}", path.display())),
    };
    apply(&bytes, value).map_err(|e| format!("{}: {e}", path.display()))
}
fn invalid_byte(bytes: &[u8], pos: usize) -> String {
    let byte = bytes[pos];
    format!(
        "cannot read: 'utf-8' codec can't decode byte 0x{byte:02x} in position {pos}: invalid start byte"
    )
}
fn apply(bytes: &[u8], value: &mut bool) -> Result<(), String> {
    let raw = std::str::from_utf8(bytes).map_err(|e| invalid_byte(bytes, e.valid_up_to()))?;
    let table = raw.parse::<toml::Table>().map_err(|e| syntax(raw, &e))?;
    for (section, entry) in table {
        let Some(fields) = entry.as_table() else {
            return Err(format!(
                "{section}: unknown key (settings live in tables such as [pr] or [watchers])"
            ));
        };
        validate(&section, fields, value)?;
    }
    Ok(())
}
fn validate(section: &str, fields: &toml::Table, value: &mut bool) -> Result<(), String> {
    for (name, setting) in fields {
        let key = format!("{section}.{name}");
        field(&key, setting).map_err(|msg| format!("{key}: {msg}"))?;
        if key == "guard.big_repo" {
            *value = setting.as_bool() == Some(true);
        }
    }
    Ok(())
}
fn field(key: &str, setting: &Value) -> Result<(), String> {
    let ty = kind(setting);
    let expected = match key {
        "guard.big_repo"
        | "legacy.scan"
        | "pi.deepseek"
        | "review.acceptance_gate"
        | "review.finalize_comment" => ("bool", "true or false"),
        "focus.pattern" | "focus.architect" => ("str", "a string"),
        "review.finalize_commands" | "legacy.exempt" | "audit.merge_gate_checks" => {
            ("list", "a list of strings")
        }
        "legacy.rules" => ("list", "a list of tables"),
        _ if global(key) => {
            return Err("is a global setting; set it in the global ~/.orch/settings.toml".into());
        }
        _ => return Err("unknown key".into()),
    };
    if ty != expected.0 {
        return Err(format!("must be {}, got {ty}", expected.1));
    }
    Ok(())
}
fn global(key: &str) -> bool {
    let Some((section, _)) = key.split_once('.') else {
        return false;
    };
    matches!(
        section,
        "alerts"
            | "architects"
            | "doctor"
            | "heavy_slots"
            | "herdr"
            | "hog"
            | "host"
            | "install"
            | "models"
            | "pr"
            | "pr_tabs"
            | "providers"
            | "recycle"
            | "remote"
            | "remote_control"
            | "statusline"
            | "user_questions"
            | "user_todo"
            | "watchers"
            | "workers"
    ) || matches!(key, "legacy.map_repo" | "review.attribution_trailer")
}
fn kind(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "str",
        Value::Integer(_) => "int",
        Value::Table(_) => "dict",
        Value::Array(_) => "list",
        Value::Float(_) => "float",
        Value::Datetime(_) => "datetime",
        Value::Boolean(_) => "bool",
    }
}
fn syntax(raw: &str, error: &toml::de::Error) -> String {
    let pos = error.span().map_or(raw.len(), |s| s.start);
    let prefix = raw.get(..pos).unwrap_or(raw);
    let line = prefix.matches('\n').count() + 1;
    let col = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    let reason = match error.message() {
        "unclosed table, expected `]`" => "Expected ']' at the end of a table declaration",
        message => message,
    };
    format!("invalid TOML: {reason} (at line {line}, column {col})")
}

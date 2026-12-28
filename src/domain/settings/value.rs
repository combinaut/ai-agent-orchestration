use super::{Error, Kind, Result, Setting};
use toml_edit::{Array, Value};

pub(crate) fn separator(kind: Kind) -> Option<char> {
    match kind {
        Kind::List(c) => Some(c),
        Kind::Paths => Some(':'),
        Kind::Tiers | Kind::Providers | Kind::Blocks => Some(','),
        _ => None,
    }
}

pub(super) fn typed(s: &Setting, raw: &str) -> Result<Value> {
    if raw.chars().any(char::is_control) {
        return Err(Error("contains a control character".into()));
    }
    if let Some(sep) = separator(s.kind) {
        let items: Array = raw.split(sep).filter(|_| !raw.is_empty()).collect();
        return Ok(Value::Array(items));
    }
    match s.kind {
        Kind::Boolean => Ok(Value::from(raw == "1")),
        Kind::Integer | Kind::Number => number(s, raw.trim()),
        _ => Ok(Value::from(raw)),
    }
}

fn number(s: &Setting, raw: &str) -> Result<Value> {
    let value = raw
        .parse::<f64>()
        .map_err(|_| Error("not a number".into()))?;
    let minimum = minimum(s.key);
    check_range(s, value, minimum)?;
    match raw.parse::<i64>() {
        Ok(n) => Ok(Value::from(n)),
        Err(_) if s.kind == Kind::Number => Ok(Value::from(value)),
        Err(_) => Err(Error("not a whole number".into())),
    }
}
fn minimum(key: &str) -> i32 {
    match key {
        "workers.wait_repeat_s" => 60,
        "doctor.timeout_s"
        | "audit.packs_max"
        | "audit.worktrees_max"
        | "audit.page_prs"
        | "audit.page_nodes"
        | "legacy.scans_max"
        | "legacy.reads_max"
        | "heavy_slots.max"
        | "workers.ask_timeout_s"
        | "architects.idle_s" => 1,
        _ => 0,
    }
}
fn check_range(s: &Setting, value: f64, minimum: i32) -> Result<()> {
    if !value.is_finite() {
        return Err(Error("must be a finite number".into()));
    }
    if value < f64::from(minimum) {
        return Err(Error(format!("must be at least {minimum}")));
    }
    if matches!(
        s.key,
        "audit.page_prs" | "audit.page_nodes" | "recycle.pct" | "host.pressure_min_pct"
    ) && value > 100.0
    {
        return Err(Error("must be at most 100".into()));
    }
    if s.key == "alerts.escalate_ratio" && value <= 1.0 {
        return Err(Error("must be more than 1".into()));
    }
    Ok(())
}

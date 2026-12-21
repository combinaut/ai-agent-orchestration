use super::{Error, Kind, Layer, Result, Setting, Values, settings};
use toml_edit::{Array, Document, Value};

#[derive(Clone, Default)]
pub(crate) struct Draft {
    pub env: Values,
    file: Values,
    pub edits: Values,
    original: Values,
    pub pending: Vec<&'static str>,
}

impl Draft {
    pub(crate) fn load(&mut self, text: &str) -> Result<()> {
        let layer = Layer::parse("settings".into(), text, "~", &mut vec![])?;
        self.file = layer.values;
        Ok(())
    }

    fn saved(&self, s: &Setting) -> &str {
        self.file.get(s.env).map_or(s.default, String::as_str)
    }

    pub(crate) fn value(&self, s: &Setting) -> &str {
        self.env
            .get(s.env)
            .or_else(|| self.edits.get(s.env))
            .map_or_else(|| self.saved(s), String::as_str)
    }

    pub(crate) fn note(&self, s: &Setting) -> String {
        if self.env.contains_key(s.env) {
            return format!("env {} wins", s.env);
        }
        if !self.edits.contains_key(s.env) && !self.file.contains_key(s.env) {
            return "default".into();
        }
        String::new()
    }

    pub(crate) fn writable(&self, s: &Setting) -> Result<()> {
        if self.env.contains_key(s.env) {
            return Err(Error(format!("env {} wins; nothing written", s.env)));
        }
        if self.original.get(s.env).is_some_and(|v| v != self.saved(s)) {
            return Err(Error(format!(
                "{} changed in the file. Press r to revert this edit.",
                s.key
            )));
        }
        Ok(())
    }

    pub(crate) fn stage(&mut self, s: &Setting, value: &str) -> Result<()> {
        self.writable(s)?;
        if value == self.saved(s) {
            self.revert(s);
            return Ok(());
        }
        let v = typed(s, value)?;
        let mut checked = Self::default();
        checked.load(&format!("{} = {v}", s.key))?;
        let baseline = self.saved(s).to_owned();
        self.original.insert(s.env, baseline);
        self.edits.insert(s.env, checked.saved(s).to_owned());
        Ok(())
    }

    pub(crate) fn revert(&mut self, s: &Setting) {
        self.edits.remove(s.env);
        self.original.remove(s.env);
    }

    pub(crate) fn changed(&self, status_only: bool) -> Vec<&'static Setting> {
        settings()
            .filter(|s| self.edits.contains_key(s.env) && (!status_only || s.kind == Kind::Blocks))
            .collect()
    }

    pub(crate) fn render(&self, text: &str, changes: &[&Setting]) -> Result<String> {
        let mut result = text.to_owned();
        for s in changes {
            self.writable(s)?;
            replace(&mut result, s, &typed(s, &self.edits[s.env])?)?;
        }
        Self::default().load(&result)?;
        Ok(result)
    }
}

fn replace(text: &mut String, s: &Setting, value: &Value) -> Result<()> {
    let doc = Document::parse(text.as_str()).map_err(|e| Error(e.to_string()))?;
    let (table, key) = s.key.split_once('.').ok_or_else(|| Error(s.key.into()))?;
    let section = doc.get(table);
    if let Some(span) = section
        .and_then(|t| t.get(key))
        .and_then(toml_edit::Item::span)
    {
        text.replace_range(span, &value.to_string());
        return Ok(());
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if let Some(t) = section.and_then(toml_edit::Item::as_inline_table) {
        let end = t.span().ok_or_else(|| Error(s.key.into()))?.end - 1;
        let comma = if t.is_empty() || t.trailing_comma() {
            ""
        } else {
            ", "
        };
        text.insert_str(end, &format!("{comma}{key} = {value}"));
        return Ok(());
    }
    if let Some(t) = section
        .and_then(toml_edit::Item::as_table)
        .filter(|t| !t.is_dotted())
    {
        let end = t.span().ok_or_else(|| Error(s.key.into()))?.end;
        text.insert_str(end, &format!("{nl}{key} = {value}"));
    } else if section.is_some() {
        text.insert_str(0, &format!("{} = {value}{nl}", s.key));
    } else {
        use std::fmt::Write;
        let _ = write!(text, "{nl}[{table}]{nl}{key} = {value}{nl}");
    }
    Ok(())
}

pub(crate) fn separator(kind: Kind) -> Option<char> {
    match kind {
        Kind::List(c) => Some(c),
        Kind::Paths => Some(':'),
        Kind::Tiers | Kind::Providers | Kind::Blocks => Some(','),
        _ => None,
    }
}

fn typed(s: &Setting, raw: &str) -> Result<Value> {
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

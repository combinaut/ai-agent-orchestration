use super::{Error, Layer, Result, Setting, Values, settings, value::typed};
use toml_edit::{Document, Value};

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
        if s.key == "pr.since"
            && !value.is_empty()
            && !value
                .parse::<jiff::civil::Date>()
                .is_ok_and(|date| date.to_string() == value)
        {
            return Err(Error("pr.since must be YYYY-MM-DD".into()));
        }
        if value == self.saved(s) {
            self.revert(s);
            return Ok(());
        }
        if !value.is_empty()
            && crate::domain::agents::providers::wizard::TOOLS
                .iter()
                .any(|tool| tool.models.contains(&s.key) && !tool.valid_model(value))
        {
            return Err(Error(
                "Use a model ID without spaces or shell characters.".into(),
            ));
        }
        let v = typed(s, value)?;
        let mut checked = Self::default();
        checked.load(&format!("{} = {v}", s.key))?;
        if checked.saved(s) == self.saved(s) {
            self.revert(s);
            return Ok(());
        }
        let baseline = self.saved(s).to_owned();
        self.original.insert(s.env, baseline);
        self.edits.insert(s.env, checked.saved(s).to_owned());
        Ok(())
    }

    pub(crate) fn revert(&mut self, s: &Setting) {
        self.edits.remove(s.env);
        self.original.remove(s.env);
    }

    pub(crate) fn changed(&self) -> Vec<&'static Setting> {
        settings()
            .filter(|s| self.edits.contains_key(s.env))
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

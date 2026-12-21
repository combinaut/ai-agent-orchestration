use super::Error;
use crate::domain::settings;
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Conversion {
    pub original: String,
    pub updated: String,
    pub changes: Vec<&'static str>,
}

pub(crate) fn convert(path: &Path, text: &str) -> Result<Option<Conversion>, Error> {
    if !text.contains("extra_pattern") && !text.contains("exempt_paths") {
        return Ok(None);
    }
    let label = path.display();
    let failure = |reason: &str| {
        Error::Refused(format!(
            "{label}: cannot convert the removed legacy settings. {reason}"
        ))
    };
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| failure(e.message()))?;
    let Some(section) = doc.get_mut("legacy").and_then(Item::as_table_like_mut) else {
        return Ok(None);
    };
    let changes = convert_keys(section, &failure)?;
    if changes.is_empty() {
        return Ok(None);
    }
    let updated = doc.to_string();
    settings::repo(&label.to_string(), &updated, true).map_err(|e| failure(&e.to_string()))?;
    Ok(Some(Conversion {
        original: text.into(),
        updated,
        changes,
    }))
}

fn append(section: &mut dyn toml_edit::TableLike, pattern: &str) -> Result<(), &'static str> {
    regex::Regex::new(pattern).map_err(|_| "Invalid legacy.extra_pattern")?;
    let mut rule = Table::new();
    rule.insert("kind", value("LEGACY"));
    rule.insert("pattern", value(pattern));
    rule.insert("paths", value(Array::from_iter(["**"])));
    if !section.contains_key("rules") {
        section.insert("rules", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let rules = section
        .get_mut("rules")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or("Expected [[legacy.rules]]")?;
    rules.push(rule);
    Ok(())
}

fn convert_keys(
    section: &mut dyn toml_edit::TableLike,
    failure: &impl Fn(&str) -> Error,
) -> Result<Vec<&'static str>, Error> {
    let mut changes = vec![];
    if let Some(old) = section.remove("exempt_paths") {
        if section.contains_key("exempt") {
            return Err(failure("Both exempt_paths and exempt are present"));
        }
        section.insert("exempt", old);
        changes.push("legacy.exempt_paths -> legacy.exempt");
    }
    if let Some(old) = section.remove("extra_pattern") {
        let pattern = old
            .as_str()
            .ok_or_else(|| failure("extra_pattern must be text"))?;
        if !pattern.is_empty() {
            append(section, pattern).map_err(failure)?;
        }
        changes.push("legacy.extra_pattern -> [[legacy.rules]]");
    }
    Ok(changes)
}

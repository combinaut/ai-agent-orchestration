use super::Error;
use crate::domain::settings;
use std::path::Path;
use toml_edit::{ArrayOfTables, DocumentMut, Item};

#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Conversion {
    pub original: String,
    pub updated: String,
    pub changes: Vec<&'static str>,
}

pub(crate) fn convert(path: &Path, text: &str) -> Result<Option<Conversion>, Error> {
    let change = convert_legacy(path, text)?;
    if let Some(change) = &change {
        settings::repo(&path.display().to_string(), &change.updated, true).map_err(|e| {
            Error::Refused(format!("cannot convert the removed legacy settings. {e}"))
        })?;
    }
    Ok(change)
}

pub(crate) fn global<'a>(path: &Path, text: &'a str) -> Result<std::borrow::Cow<'a, str>, Error> {
    let Some((updated, _)) = global_legacy(path, text)? else {
        return Ok(std::borrow::Cow::Borrowed(text));
    };
    Ok(std::borrow::Cow::Owned(updated))
}

pub(crate) fn global_legacy(path: &Path, text: &str) -> Result<Option<(String, String)>, Error> {
    if !text.contains("extra_pattern") && !text.contains("exempt_paths") {
        return Ok(None);
    }
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| Error::Refused(e.to_string()))?;
    let Some(section) = doc.get_mut("legacy").and_then(Item::as_table_like_mut) else {
        return Ok(None);
    };
    let (snippet, saved) = retired_keys(section);
    if saved.is_empty() {
        return Ok(None);
    }
    let change = convert(path, &snippet.to_string())?
        .ok_or_else(|| Error::Refused("Cannot convert legacy settings".into()))?;
    let mut updated = format!("{doc}\n");
    for entry in saved {
        updated.push_str(&entry);
        updated.push('\n');
    }
    let note = format!(
        "Add these settings to the repo's .orchestration.local.toml:\n{}",
        change.updated
    );
    Ok(Some((updated, note)))
}

fn convert_legacy(path: &Path, text: &str) -> Result<Option<Conversion>, Error> {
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
    Ok(Some(Conversion {
        original: text.into(),
        updated,
        changes,
    }))
}

fn append(section: &mut dyn toml_edit::TableLike, pattern: &str) -> Result<(), &'static str> {
    regex::Regex::new(pattern).map_err(|_| "Invalid legacy.extra_pattern")?;
    if !section.contains_key("rules") {
        section.insert("rules", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let rules = section
        .get_mut("rules")
        .and_then(Item::as_array_of_tables_mut)
        .ok_or("Expected [[legacy.rules]]")?;
    rules.push(super::conversion::legacy_rule(pattern));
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

fn retired_keys(section: &mut dyn toml_edit::TableLike) -> (DocumentMut, Vec<String>) {
    let mut snippet = DocumentMut::new();
    snippet["legacy"] = Item::Table(toml_edit::Table::new());
    let mut saved = Vec::new();
    for key in ["extra_pattern", "exempt_paths"] {
        let prefix = section
            .key(key)
            .and_then(|name| name.leaf_decor().prefix())
            .and_then(toml_edit::RawString::as_str)
            .unwrap_or_default()
            .to_owned();
        if let Some(value) = section.remove(key) {
            let commented = value.to_string().replace('\n', "\n# ");
            saved.push(format!("{prefix}# legacy.{key} = {commented}"));
            snippet["legacy"][key] = value;
        }
    }
    (snippet, saved)
}

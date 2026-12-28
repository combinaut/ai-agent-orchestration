use super::{Error, Settings};
use crate::domain::settings::{edit::Draft, settings};
use toml_edit::DocumentMut;

pub(crate) fn prepare(config: &Settings, text: &str, old: Option<&str>) -> Result<String, Error> {
    let crlf = text
        .split_once('\n')
        .is_some_and(|(line, _)| line.ends_with('\r'));
    let result = render(config, text, old)?;
    if crlf {
        return Ok(result.replace("\r\n", "\n").replace('\n', "\r\n"));
    }
    Ok(result)
}

fn render(config: &Settings, text: &str, old: Option<&str>) -> Result<String, Error> {
    let text = super::global(&config.path, text)?;
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| Error::Refused(e.to_string()))?;
    retire(&mut doc);
    let mut draft = Draft::default();
    let text = doc.to_string();
    draft.load(&text)?;
    if doc
        .get("statusline")
        .and_then(|t| t.get("blocks"))
        .is_none()
    {
        draft.edits.insert(
            "ORCH_STATUSLINE_BLOCKS",
            crate::domain::settings::BLOCKS.join(","),
        );
    }
    for setting in settings().filter(|s| s.global()) {
        if let Some(value) = config.legacy_values.get(setting.env) {
            draft.stage(setting, value)?;
        }
    }
    let mut result = String::new();
    for line in old
        .into_iter()
        .flat_map(str::lines)
        .filter(|s| s.trim_start().starts_with('#'))
    {
        result.push_str(line);
        result.push('\n');
    }
    result.push_str(&draft.render(&text, &draft.changed())?);
    Ok(result)
}

fn retire(doc: &mut DocumentMut) {
    for (section, key) in super::RETIRED {
        if matches!(section, "pr" | "focus" | "audit")
            && doc
                .get(section)
                .is_some_and(toml_edit::Item::is_inline_table)
        {
            continue;
        }
        if let Some(t) = doc
            .get_mut(section)
            .and_then(toml_edit::Item::as_table_like_mut)
        {
            t.remove(key);
        }
    }
}

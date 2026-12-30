use super::{Options, io, layout};
mod ownership;
use ownership::block;
pub(crate) fn strip(mut text: String, name: &str) -> io::Result<String> {
    let personal = extract(&mut text, name)?;
    if let Some((left, body)) = personal {
        text.insert_str(left, &body);
    }
    Ok(text)
}

fn extract(text: &mut String, name: &str) -> io::Result<Option<(usize, String)>> {
    let start = format!("# >>> combinaut.agents {name}");
    let end = format!("# <<< combinaut.agents {name}");
    if !text.contains(&start) && !text.contains(&end) {
        return Ok(None);
    }
    let left = text.find(&start).unwrap_or_default();
    let right = text.find(&end).unwrap_or_default();
    let unique = |s: &str| text.matches(s).count() == 1 && text.lines().any(|line| line == s);
    if left > right || !unique(&start) || !unique(&end) {
        return Err(io::Error::other(format!(
            "Invalid sidebar markers for {name}"
        )));
    }
    let finish = right + end.len();
    let newline = ["\r\n", "\n"]
        .into_iter()
        .find(|s| text[finish..].starts_with(s))
        .unwrap_or("");
    let body = &text[left + start.len()..right];
    let manual = name == "theme" && manual_theme(text);
    let personal = ownership::personal(
        name,
        &body.trim_start_matches(['\r', '\n']).replace("\r\n", "\n"),
        manual,
    )?;
    text.replace_range(left..finish + newline.len(), "");
    let personal = if newline == "\r\n" {
        personal.replace('\n', newline)
    } else {
        personal
    };
    Ok(Some((left, personal)))
}
fn manual_theme(text: &str) -> bool {
    parse(text).is_ok_and(|data| {
        data.get("theme")
            .and_then(|theme| theme.get("auto_switch"))
            .and_then(toml::Value::as_bool)
            == Some(false)
    })
}
fn insert(text: &mut String, table: &str, content: &str) {
    let key = format!("[{table}]");
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        offset += line.len();
        if line.trim_start().starts_with(&key) {
            text.insert_str(offset, content);
            return;
        }
    }
    text.push_str(&key);
    text.push('\n');
    text.push_str(content);
}
fn background(theme: &str, palette: &str) -> String {
    let (dark, selected) = if palette == "Slate" {
        ("#172032", "#354569")
    } else {
        ("#291b47", "#483b70")
    };
    let light = "sidebar_bg = \"#f9f5d7\"\nactive_row_bg = \"#ddd8f4\"";
    let night = format!("sidebar_bg = \"{dark}\"\nactive_row_bg = \"{selected}\"");
    match theme {
        "System" => format!(
            "[theme.custom.dark]\n{night}\noverlay0 = \"#d8d5eb\"\noverlay1 = \"#d8d5eb\"\n[theme.custom.light]\n{light}\noverlay0 = \"#44415a\"\noverlay1 = \"#44415a\""
        ),
        "Light" => format!("[theme.custom]\n{light}"),
        _ => format!("[theme.custom]\n{night}"),
    }
}
fn parse(text: &str) -> io::Result<toml::Table> {
    toml::from_str(text).map_err(io::Error::other)
}
const TABS: &str = r#"tab_bar_right = [{type = "command", command = "cat \"${ORCH_HOME:-$HOME/.orch}/state/sidebar/sidebar${HERDR_SESSION:+-$HERDR_SESSION}.txt\"", interval_seconds = 3, timeout_seconds = 2}]"#;
fn appearance(
    text: &mut String,
    data: &toml::Table,
    theme: &str,
    palette: &str,
    colours: &str,
) -> io::Result<()> {
    let owned = |k: &str| data.get("theme").and_then(|v| v.get(k)).is_some();
    if ["auto_switch", "name", "light_name", "dark_name"]
        .into_iter()
        .any(owned)
    {
        text.push_str(colours);
        return Ok(());
    }
    let choice = match theme {
        "Light" => "name = \"gruvbox-light\"",
        "Dark" => "name = \"gruvbox\"",
        _ => "auto_switch = true",
    };
    insert(text, "theme", &block("theme", choice)?);
    if !owned("custom") && palette != "Herdr" {
        text.push_str(&ownership::mixed(
            "palette",
            &background(theme, palette),
            colours,
        )?);
    } else {
        text.push_str(colours);
    }
    Ok(())
}
fn extract_rows(text: &mut String) -> io::Result<String> {
    let Some((left, body)) = extract(text, "rows")? else {
        return Ok(String::new());
    };
    let mut fields = body
        .parse::<toml_edit::DocumentMut>()
        .map_err(io::Error::other)?;
    let mut rows = toml_edit::DocumentMut::new();
    if let Some(sidebar) = fields
        .get_mut("ui")
        .and_then(toml_edit::Item::as_table_mut)
        .and_then(|ui| ui.remove("sidebar"))
    {
        let mut ui = toml_edit::Table::new();
        ui.set_implicit(true);
        ui.insert("sidebar", sidebar);
        rows.insert("ui", toml_edit::Item::Table(ui));
    }
    text.insert_str(left, &fields.to_string());
    Ok(rows.to_string())
}

fn extract_colours(text: &mut String) -> io::Result<String> {
    let Some((left, body)) = extract(text, "palette")? else {
        return Ok(String::new());
    };
    let data = parse(&body)?;
    let theme = data.get("theme").and_then(toml::Value::as_table);
    if data.len() == 1 && theme.is_some_and(|t| t.len() == 1 && t.contains_key("custom")) {
        return Ok(body);
    }
    text.insert_str(left, &body);
    Ok(String::new())
}
pub(crate) fn render(old: &str, o: &Options) -> io::Result<String> {
    let theme = o.choice("theme");
    let mut text = old.replace("\r\n", "\n");
    let rows = extract_rows(&mut text)?;
    let mut text = ["tabs", "theme"].into_iter().try_fold(text, strip)?;
    let colours = extract_colours(&mut text)?;
    let data = parse(&text)?;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let ui = |k: &str| data.get("ui").and_then(|v| v.get(k));
    if ui("tab_bar_right").is_none() {
        insert(&mut text, "ui", &block("tabs", TABS)?);
    }
    appearance(&mut text, &data, theme, o.choice("palette"), &colours)?;
    if ui("sidebar").is_some_and(|s| s.get("agents").is_some() || s.get("spaces").is_some()) {
        text.push_str(&rows);
    } else {
        text.push_str(&ownership::mixed("rows", &layout(), &rows)?);
    }
    parse(&text)?;
    Ok(if old.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text
    })
}

#[cfg(test)]
mod tests;

#[test]
fn theme_fields_before_rows_leave_the_block() {
    let mut text = "[theme]\n# >>> combinaut.agents rows\nname = 'nord'\n[ui.sidebar.agents]\nrow_gap = 3\n# <<< combinaut.agents rows\n".to_owned();
    let rows = extract_rows(&mut text).unwrap();
    assert_eq!(text, "[theme]\nname = 'nord'\n");
    assert_eq!(rows, "[ui.sidebar.agents]\nrow_gap = 3\n");
}

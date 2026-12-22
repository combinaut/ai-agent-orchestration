use super::{Options, io, layout};
pub(crate) fn strip(mut text: String, name: &str) -> io::Result<String> {
    let start = format!("# >>> combinaut.agents {name}");
    let end = format!("# <<< combinaut.agents {name}");
    if !text.contains(&start) && !text.contains(&end) {
        return Ok(text);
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
    text.replace_range(left..finish + newline.len(), "");
    Ok(text)
}
fn block(name: &str, body: &str) -> String {
    format!("# >>> combinaut.agents {name}\n{body}\n# <<< combinaut.agents {name}\n")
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
fn appearance(text: &mut String, data: &toml::Table, theme: &str, palette: &str) {
    let owned = |k: &str| data.get("theme").and_then(|v| v.get(k)).is_some();
    if owned("auto_switch") || owned("name") {
        return;
    }
    let choice = match theme {
        "Light" => "name = \"gruvbox-light\"",
        "Dark" => "name = \"gruvbox\"",
        _ => "auto_switch = true",
    };
    insert(text, "theme", &block("theme", choice));
    if !owned("custom") && palette != "Herdr" {
        text.push_str(&block("palette", &background(theme, palette)));
    }
}
pub(crate) fn render(old: &str, o: &Options) -> io::Result<String> {
    let theme = o.choice("theme");
    let mut text = ["rows", "tabs", "theme", "palette"]
        .into_iter()
        .try_fold(old.replace("\r\n", "\n"), strip)?;
    let data = parse(&text)?;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    let ui = |k: &str| data.get("ui").and_then(|v| v.get(k));
    if ui("tab_bar_right").is_none() {
        insert(&mut text, "ui", &block("tabs", TABS));
    }
    appearance(&mut text, &data, theme, o.choice("palette"));
    if !ui("sidebar").is_some_and(|s| s.get("agents").is_some() || s.get("spaces").is_some()) {
        text.push_str(&block("rows", &layout(theme)));
    }
    parse(&text)?;
    Ok(if old.contains("\r\n") {
        text.replace('\n', "\r\n")
    } else {
        text
    })
}

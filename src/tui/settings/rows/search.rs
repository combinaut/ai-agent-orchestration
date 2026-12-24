use super::{Line, UnicodeWidthStr, clean};

pub(super) fn search_line(text: &str, width: usize) -> String {
    let text = clean(text);
    if text.width() <= width {
        return text;
    }
    let suffix = if text.ends_with(" >") { "… >" } else { "…" };
    if width < suffix.width() {
        return if text.ends_with(" >") && width > 0 {
            ">"
        } else {
            ""
        }
        .into();
    }
    let mut room = width - suffix.width();
    let line = Line::from(text.as_str());
    let mut output: String = line
        .styled_graphemes(ratatui::style::Style::default())
        .map_while(|grapheme| {
            room = room.checked_sub(grapheme.symbol.width())?;
            Some(grapheme.symbol)
        })
        .collect();
    output.push_str(suffix);
    output
}

use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

pub(super) fn wrap(line: Line<'static>, width: u16) -> Vec<Line<'static>> {
    if line.width() <= usize::from(width) {
        return vec![line];
    }
    let text = line.to_string();
    let indent = usize::from(text.starts_with("    ")) * 4;
    let text = &text[indent..];
    let room = usize::from(width).saturating_sub(indent).max(1);
    let wrap = |line| crate::tui::widgets::wrap::wrap_after_prefix(line, indent, width);
    if !text
        .split_whitespace()
        .any(|word| word.contains('/') && word.width() > room)
    {
        return wrap(line);
    }
    let mut output = String::new();
    for word in text.split_inclusive(char::is_whitespace) {
        let path = word.trim_end();
        if path.contains('/') && path.width() > room {
            push_path(&mut output, path, room);
        } else {
            output.push_str(word);
        }
    }
    output
        .lines()
        .flat_map(|part| wrap(Line::from(format!("{}{part}", " ".repeat(indent)))))
        .collect()
}

fn push_path(output: &mut String, path: &str, width: usize) {
    if !output.is_empty() {
        output.push('\n');
    }
    let mut used = 0;
    for name in path.split_inclusive('/') {
        if used > 0 && used + name.width() > width {
            output.push('\n');
            used = 0;
        }
        output.push_str(name);
        used += name.width();
    }
    output.push('\n');
}

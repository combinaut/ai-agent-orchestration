use ratatui::text::Line;
use unicode_width::UnicodeWidthStr;

pub(super) fn wrap(line: Line<'static>, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width);
    if line.width() <= width {
        return vec![line];
    }
    let text = line.to_string();
    if !text
        .split_whitespace()
        .any(|word| word.contains('/') && word.width() > width)
    {
        return vec![line];
    }
    let mut output = String::new();
    for word in text.split_inclusive(char::is_whitespace) {
        let path = word.trim_end();
        if path.contains('/') && path.width() > width {
            push_path(&mut output, path, width);
        } else {
            output.push_str(word);
        }
    }
    output
        .lines()
        .map(|part| Line::from(part.to_owned()))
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

use unicode_width::UnicodeWidthChar;

pub(crate) fn wrap(line: &str, width: usize) -> Vec<&str> {
    let max = width.max(1);
    let (mut start, mut col, mut space) = (0, 0, None);
    let mut out = Vec::new();
    for (pos, c) in line.char_indices() {
        let cells = c.width().unwrap_or(0);
        if col > 0 && col + cells > max {
            let (end, next) = space.filter(|&(s, _)| s > start).unwrap_or((pos, pos));
            out.push(&line[start..end]);
            start = next;
            col = line[start..pos]
                .chars()
                .filter_map(UnicodeWidthChar::width)
                .sum();
            space = None;
        }
        col += cells;
        if c.is_whitespace() {
            space = Some((pos, pos + c.len_utf8()));
        }
    }
    out.push(&line[start..]);
    out
}

pub(super) fn wrap_indented(prefix: &str, body: &str, width: usize) -> Vec<String> {
    let indent = prefix
        .chars()
        .filter_map(UnicodeWidthChar::width)
        .sum::<usize>();
    let pad = if indent + 4 < width { indent } else { 0 };
    let max = width.saturating_sub(pad).max(1);
    wrap(body, max)
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            if i == 0 {
                format!("{prefix}{part}")
            } else {
                format!("{}{part}", " ".repeat(pad))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{
        editor::Editor,
        follow::{Page, Row},
    };

    #[test]
    fn follow_page_and_editor_wrap_between_words_at_94_80_and_44() {
        let text = "Ship the invoice fix now or after the audit? answer: after the audit (not delivered yet, queued 11:46: cannot reach Herdr)";
        let row = Row {
            source: "billing.md".into(),
            heading: "Architect::Billing".into(),
            text: text.into(),
            display: text.into(),
            id: "billing.md\0text".into(),
            generation: None,
        };
        for width in [94usize, 80, 44] {
            let mut page = Page::default();
            let screen = page.screen(
                std::slice::from_ref(&row),
                "empty",
                &[],
                (width, 20),
                "footer",
                &[],
            );
            assert!(
                text.split_whitespace().all(|w| screen.contains(w)),
                "width {width}: word cut in:\n{screen}"
            );
            assert_eq!(
                page.hits.len(),
                screen.lines().filter(|l| !l.is_empty()).count() - 1
            );
        }
        let mut ed = Editor::new(&row);
        ed.entry = "hello ".into();
        let joined = ed.footer((44, 10)).join("\n");
        assert!(joined.contains("hello ▏"), "cursor space lost:\n{joined}");
    }
}

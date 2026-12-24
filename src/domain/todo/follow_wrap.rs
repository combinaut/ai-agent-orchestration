use unicode_width::UnicodeWidthChar;

pub(crate) fn wrap(line: &str, width: usize) -> Vec<&str> {
    let max = width.max(1);
    let (mut start, mut col, mut space) = (0, 0, None);
    let mut out = Vec::new();
    for (pos, c) in line.char_indices() {
        let cells = c.width().unwrap_or(0);
        if col > 0 && col + cells > max && c.is_whitespace() {
            out.push(&line[start..pos]);
            start = pos + c.len_utf8();
            col = 0;
            space = None;
            continue;
        }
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
    if start < line.len() || out.is_empty() {
        out.push(&line[start..]);
    }
    out
}

pub(super) fn wrap_indented(prefix: &str, body: &str, width: usize) -> Vec<String> {
    let indent = prefix
        .chars()
        .filter_map(UnicodeWidthChar::width)
        .sum::<usize>();
    if indent + 4 >= width {
        return wrap(&format!("{prefix}{body}"), width)
            .into_iter()
            .map(str::to_owned)
            .collect();
    }
    let max = width.saturating_sub(indent).max(1);
    wrap(body, max)
        .into_iter()
        .enumerate()
        .map(|(i, part)| {
            if i == 0 {
                format!("{prefix}{part}")
            } else {
                format!("{}{part}", " ".repeat(indent))
            }
        })
        .collect()
}

pub(super) fn footer_lines(
    page: &mut super::follow::Page,
    rows: &[super::follow::Row],
    width: usize,
    base_room: usize,
    footer: &str,
) -> (Vec<String>, Vec<String>) {
    let short = width.saturating_sub(1).max(1);
    let (lines, total) = page.paginate(rows, width, base_room);
    let status = page.status_text(total, rows.len(), footer);
    let wrapped: Vec<String> = wrap(&status, short)
        .into_iter()
        .map(str::to_owned)
        .collect();
    if wrapped.len() <= 1 {
        return (lines, wrapped);
    }
    let room = base_room.saturating_sub(wrapped.len() - 1).max(1);
    let (lines, total) = page.paginate(rows, width, room);
    let status = page.status_text(total, rows.len(), footer);
    let space = (base_room + 1).saturating_sub(lines.len().max(usize::from(rows.is_empty())));
    (
        lines,
        wrap(&status, short)
            .into_iter()
            .take(space)
            .map(str::to_owned)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::{
        editor::Editor,
        follow::{Page, Row},
    };
    use super::{wrap, wrap_indented};
    use unicode_width::UnicodeWidthChar;

    fn check_page(row: &Row, text: &str, width: usize) {
        let mut page = Page::default();
        let screen = page.screen(
            std::slice::from_ref(row),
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

    fn check_indented(prefix: &str) {
        for width in 1..=12 {
            let lines = wrap_indented(prefix, "alpha beta", width);
            assert!(
                lines.iter().all(|l| {
                    l.chars().filter_map(UnicodeWidthChar::width).sum::<usize>() <= width
                }),
                "width {width} prefix {prefix:?}: {lines:?}"
            );
            let joined: String = lines.iter().map(|l| l.trim()).collect();
            assert!(joined.contains("alpha") && joined.contains("beta"));
        }
    }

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
            check_page(&row, text, width);
        }
        let mut ed = Editor::new(&row);
        ed.entry = "hello ".into();
        let joined = ed.footer((44, 10)).join("\n");
        assert!(joined.contains("hello ▏"), "cursor space lost:\n{joined}");

        assert_eq!(wrap("hello world", 5), ["hello", "world"]);
        assert_eq!(wrap("abcde fghij", 5), ["abcde", "fghij"]);
        for prefix in ["1. ", "10. ", "100. "] {
            check_indented(prefix);
        }
        let mut page = Page::default();
        let narrow = page.screen(
            std::slice::from_ref(&row),
            "empty",
            &[],
            (44, 20),
            "keyboard: number then Enter to jump",
            &[],
        );
        let collapsed = narrow.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(collapsed.contains("a answer"), "{narrow}");
    }

    #[test]
    fn footer_caps_at_available_rows_on_narrow_widths() {
        let row = Row {
            source: "billing.md".into(),
            heading: "Architect::Billing".into(),
            text: "Ship".into(),
            display: "Ship".into(),
            id: "billing.md\0text".into(),
            generation: None,
        };
        let mut page = Page::default();
        for width in 1..=8 {
            let screen = page.screen(
                &[row.clone(), row.clone()],
                "empty",
                &[],
                (width, 20),
                "keyboard: number then Enter to jump",
                &[],
            );
            assert!(
                screen.lines().count() < 20,
                "width {width} overflowed 20 rows ({}):\n{screen}",
                screen.lines().count()
            );
        }
    }
}

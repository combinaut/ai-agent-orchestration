use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(in crate::tui) fn wrap_indented(
    prefix: &Line<'static>,
    body: Line<'static>,
    indent: usize,
    width: u16,
) -> Vec<Line<'static>> {
    let max_width = usize::from(width).saturating_sub(indent).max(1);
    let style = body.style;
    wrap_spans(body.spans, max_width)
        .into_iter()
        .enumerate()
        .map(|(i, spans)| {
            let mut line = if i == 0 {
                prefix.clone()
            } else {
                Line::from(" ".repeat(indent))
            };
            line.style = style;
            line.spans.extend(spans);
            line
        })
        .collect()
}

pub(in crate::tui) fn wrap_after_prefix(
    line: Line<'static>,
    indent: usize,
    width: u16,
) -> Vec<Line<'static>> {
    if line.width() <= usize::from(width.max(1)) {
        return vec![line];
    }
    let (prefix, body) = split_at_width(line, indent);
    wrap_indented(&prefix, body, indent, width)
}

pub(in crate::tui) fn wrap_pair(
    prefix: &str,
    name: Line<'static>,
    value_col: usize,
    value: Line<'static>,
    width: u16,
) -> Vec<Line<'static>> {
    let w = usize::from(width).max(1);
    let name_col = prefix.width();
    let name_w = name.width();
    let gap = value_col.saturating_sub(name_col + name_w);
    if name_col + name_w + gap + value.width() <= w {
        return vec![joined(prefix, name, gap, value)];
    }
    if w.saturating_sub(value_col) >= 20 && name_col + name_w <= value_col {
        let head = joined(prefix, name, gap, Line::default());
        return wrap_indented(&head, value, value_col, width);
    }
    let mut lines = wrap_indented(&Line::from(prefix.to_owned()), name, name_col, width);
    if value.width() > 0 {
        let pad = Line::from(" ".repeat(name_col));
        lines.extend(wrap_indented(&pad, value, name_col, width));
    }
    lines
}

fn joined(prefix: &str, name: Line<'static>, gap: usize, value: Line<'static>) -> Line<'static> {
    let mut line = Line::from(prefix.to_owned());
    line.spans.extend(name.spans);
    if gap > 0 {
        line.spans.push(" ".repeat(gap).into());
    }
    line.spans.extend(value.spans);
    line
}

fn split_span(
    span: &Span<'static>,
    budget: &mut usize,
) -> (Option<Span<'static>>, Option<Span<'static>>) {
    let cut = span
        .content
        .char_indices()
        .take_while(|&(_, ch)| {
            let cw = ch.width().unwrap_or(0);
            if *budget < cw {
                return false;
            }
            *budget -= cw;
            true
        })
        .last()
        .map_or(0, |(idx, ch)| idx + ch.len_utf8());
    let left = (cut > 0).then(|| Span::styled(span.content[..cut].to_owned(), span.style));
    let right = (cut < span.content.len())
        .then(|| Span::styled(span.content[cut..].to_owned(), span.style));
    (left, right)
}

pub(super) fn split_at_width(line: Line<'static>, target: usize) -> (Line<'static>, Line<'static>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut used = 0;
    for span in line.spans {
        if used >= target {
            right.push(span);
            continue;
        }
        let w = span.content.width();
        if used + w <= target {
            used += w;
            left.push(span);
            continue;
        }
        let first = span.content.chars().next().filter(|_| used == 0);
        let mut budget = (target - used).max(first.and_then(UnicodeWidthChar::width).unwrap_or(0));
        let (l, r) = split_span(&span, &mut budget);
        used = target;
        left.extend(l);
        right.extend(r);
    }
    (Line::from(left), Line::from(right))
}

fn tokenize_span(span: &Span<'static>, tokens: &mut Vec<(bool, Vec<Span<'static>>)>) {
    let mut rest = span.content.as_ref();
    while !rest.is_empty() {
        let space = rest.starts_with(char::is_whitespace);
        let len = rest
            .find(|c: char| c.is_whitespace() != space)
            .unwrap_or(rest.len());
        let piece = Span::styled(rest[..len].to_owned(), span.style);
        match tokens.last_mut() {
            Some((last_space, last)) if *last_space == space => last.push(piece),
            _ => tokens.push((space, vec![piece])),
        }
        rest = &rest[len..];
    }
}

struct Wrapper {
    max_width: usize,
    lines: Vec<Vec<Span<'static>>>,
    cur: Vec<Span<'static>>,
    cur_w: usize,
    space: Option<(Vec<Span<'static>>, usize)>,
}

impl Wrapper {
    fn push(&mut self, is_space: bool, tok: Vec<Span<'static>>) {
        let w: usize = tok.iter().map(Span::width).sum();
        if is_space {
            self.space = (self.cur_w > 0).then_some((tok, w));
            return;
        }
        let sw = self.space.as_ref().map_or(0, |(_, n)| *n);
        if self.cur_w > 0 && self.cur_w + sw + w <= self.max_width {
            self.cur
                .extend(self.space.take().into_iter().flat_map(|(s, _)| s));
            self.cur.extend(tok);
            self.cur_w += sw + w;
            return;
        }
        self.space = None;
        if self.cur_w > 0 {
            self.lines.push(std::mem::take(&mut self.cur));
        }
        let mut rem = Line::from(tok);
        while rem.width() > self.max_width {
            let (head, tail) = split_at_width(rem, self.max_width);
            self.lines.push(head.spans);
            rem = tail;
        }
        self.cur_w = rem.width();
        self.cur = rem.spans;
    }
}

fn wrap_spans(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Vec<Span<'static>>> {
    if spans.iter().map(Span::width).sum::<usize>() <= max_width {
        return vec![spans];
    }
    let mut tokens = Vec::new();
    for span in &spans {
        tokenize_span(span, &mut tokens);
    }
    let mut w = Wrapper {
        max_width,
        lines: Vec::new(),
        cur: Vec::new(),
        cur_w: 0,
        space: None,
    };
    for (is_space, tok) in tokens {
        w.push(is_space, tok);
    }
    if !w.cur.is_empty() || w.lines.is_empty() {
        w.lines.push(w.cur);
    }
    w.lines
}

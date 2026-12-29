use super::Rendered;
use crate::{
    domain::update::notes::Reference,
    tui::{
        theme::{clean, link},
        widgets::wrap,
    },
};
use ratatui::{
    style::Style,
    text::{Line, Span},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::tui::update) struct LinkSpan {
    pub(in crate::tui::update) line: usize,
    pub(in crate::tui::update) x: u16,
    pub(in crate::tui::update) width: u16,
    pub(in crate::tui::update) url: String,
}

struct Tracker<'a> {
    refs: Vec<(String, &'a str)>,
    index: usize,
    remaining: String,
}

impl<'a> Tracker<'a> {
    fn new(refs: &'a [Reference]) -> Self {
        let refs = refs
            .iter()
            .filter_map(|r| Some((clean(&r.label), r.url.as_deref()?)))
            .collect();
        Self {
            refs,
            index: 0,
            remaining: String::new(),
        }
    }

    fn observe(
        &mut self,
        line: usize,
        col: usize,
        text: &str,
        span_w: usize,
        width: u16,
    ) -> Option<LinkSpan> {
        let (label, url) = self.refs.get(self.index)?;
        if self.remaining.is_empty() {
            if text == label {
                self.index += 1;
                return full_span(line, col, span_w, width, url);
            }
            if let Some(rest) = label.strip_prefix(text) {
                self.remaining = rest.to_owned();
            }
            return None;
        }
        if let Some(rest) = self.remaining.strip_prefix(text) {
            self.remaining = rest.to_owned();
            if self.remaining.is_empty() {
                self.index += 1;
            }
        }
        None
    }
}

pub(super) fn collect_links(
    wrapped: &[Line<'static>],
    start_line: usize,
    width: u16,
    refs: &[Reference],
    link_style: Style,
    out: &mut Vec<LinkSpan>,
) {
    let mut tracker = Tracker::new(refs);
    if tracker.refs.is_empty() {
        return;
    }
    for (offset, line) in wrapped.iter().enumerate() {
        scan_line(
            &mut tracker,
            line,
            start_line + offset,
            width,
            link_style,
            out,
        );
    }
}

fn scan_line(
    tracker: &mut Tracker<'_>,
    line: &Line<'static>,
    line_idx: usize,
    width: u16,
    link_style: Style,
    out: &mut Vec<LinkSpan>,
) {
    let mut col = 0usize;
    for span in &line.spans {
        let span_w = span.width();
        if span.style == link_style
            && let Some(hit) = tracker.observe(line_idx, col, span.content.as_ref(), span_w, width)
        {
            out.push(hit);
        }
        col += span_w;
    }
}

pub(super) fn render_changelog(url: &str, width: u16, out: &mut Rendered) {
    if !out.lines.is_empty() {
        out.lines.push(Line::default());
    }
    let start_line = out.lines.len();
    let wrapped = wrap::wrap_indented(
        &Line::default(),
        Line::from(Span::styled("See changelog", link())),
        0,
        width,
    );
    for (offset, line) in wrapped.iter().enumerate() {
        if let Some(hit) = full_span(start_line + offset, 0, line.width(), width, url) {
            out.links.push(hit);
        }
    }
    out.lines.extend(wrapped);
}

fn full_span(line: usize, col: usize, span_w: usize, width: u16, url: &str) -> Option<LinkSpan> {
    if span_w == 0 || col.saturating_add(span_w) > usize::from(width) {
        return None;
    }
    Some(LinkSpan {
        line,
        x: u16::try_from(col).ok()?,
        width: u16::try_from(span_w).ok()?,
        url: url.to_owned(),
    })
}

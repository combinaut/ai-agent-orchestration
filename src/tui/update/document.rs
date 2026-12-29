pub(super) mod demo;
mod links;

use crate::{
    domain::update::{
        CURRENT, Release,
        notes::{Entry, Section},
        release_url,
    },
    external::update::{Offer, advisor::Advice},
    tui::{
        theme::{BOLD, HINT, accent, clean, link},
        widgets::wrap,
    },
};
pub(super) use links::LinkSpan;
use links::collect_links;
use ratatui::text::{Line, Span};

#[derive(Default)]
pub(super) struct Rendered {
    pub(super) lines: Vec<Line<'static>>,
    pub(super) links: Vec<LinkSpan>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Document {
    headline: Option<(String, String)>,
    release_url: Option<String>,
    sections: Vec<Section>,
    notice: Option<String>,
    message: String,
}

impl Document {
    pub(super) fn message(text: impl Into<String>) -> Self {
        Self {
            message: text.into(),
            ..Self::default()
        }
    }

    pub(super) fn is_same_message(&self, text: &str) -> bool {
        self.headline.is_none() && self.sections.is_empty() && self.message == text
    }

    pub(super) fn release_url(&self) -> Option<&str> {
        self.release_url.as_deref()
    }

    pub(super) fn from_release(from: String, release: &Release) -> Self {
        Self {
            headline: Some((from, release.version().to_owned())),
            release_url: release_url(&release.tag_name),
            sections: release.notes().sections.clone(),
            notice: None,
            message: String::new(),
        }
    }

    pub(super) fn from_offer(offer: &Offer) -> Self {
        let Some(release) = offer.release.as_ref().filter(|r| r.version() != CURRENT) else {
            return Self::message(offer.summary());
        };
        let mut doc = Self::from_release(CURRENT.into(), release);
        doc.notice.clone_from(&offer.notice);
        doc
    }

    pub(super) fn append_advice(&mut self, advice: &Advice) {
        if let Some(section) = Section::advice("Newer models", None, &advice.models) {
            self.sections.push(section);
        }
        if let Some(section) = Section::advice(
            "Tool updates",
            Some("(included in Update now)"),
            &advice.tools,
        ) {
            self.sections.push(section);
        }
    }

    pub(super) fn render(&self, width: u16) -> Rendered {
        let mut out = Rendered::default();
        if self.headline.is_none() && self.sections.is_empty() && self.message.is_empty() {
            out.lines = render_message("Checking for updates...", width);
            return out;
        }
        if let Some((from, to)) = &self.headline {
            let title = Line::from(vec![
                Span::styled("Update available", BOLD.fg(accent())),
                Span::raw("  "),
                Span::styled(clean(&format!("{from} → {to}")), BOLD),
            ]);
            out.lines
                .extend(wrap::wrap_indented(&Line::default(), title, 0, width));
        } else if !self.message.is_empty() {
            out.lines.extend(render_message(&self.message, width));
        }
        for section in &self.sections {
            render_section(section, width, &mut out);
        }
        render_notice(self.notice.as_deref(), width, &mut out);
        if let Some(url) = &self.release_url {
            links::render_changelog(url, width, &mut out);
        }
        out
    }
}

fn render_notice(notice: Option<&str>, width: u16, out: &mut Rendered) {
    let Some(notice) = notice.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    if !out.lines.is_empty() {
        out.lines.push(Line::default());
    }
    out.lines.extend(render_message(notice, width));
}

fn render_section(section: &Section, width: u16, out: &mut Rendered) {
    if section.items.is_empty() {
        return;
    }
    if !out.lines.is_empty() {
        out.lines.push(Line::default());
    }
    if let Some(title) = &section.title {
        let mut spans = vec![Span::styled(clean(title), BOLD.fg(accent()))];
        if let Some(sub) = &section.subtitle {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(clean(sub), HINT));
        }
        out.lines.extend(wrap::wrap_indented(
            &Line::default(),
            Line::from(spans),
            0,
            width,
        ));
    }
    for entry in &section.items {
        render_entry(entry, width, out);
    }
}

fn render_entry(entry: &Entry, width: u16, out: &mut Rendered) {
    let link_style = link();
    let mut spans = Vec::new();
    if let Some(scope) = &entry.scope {
        spans.push(Span::styled(format!("{}:", clean(scope)), BOLD));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::raw(clean(&entry.text)));
    for reference in &entry.refs {
        spans.push(Span::raw(" "));
        let style = if reference.url.is_some() {
            link_style
        } else {
            HINT
        };
        spans.push(Span::styled(clean(&reference.label), style));
    }
    let prefix = Line::from(Span::styled("• ", HINT));
    let start_line = out.lines.len();
    let wrapped = wrap::wrap_indented(&prefix, Line::from(spans), 2, width);
    collect_links(
        &wrapped,
        start_line,
        width,
        &entry.refs,
        link_style,
        &mut out.links,
    );
    out.lines.extend(wrapped);
    if let Some(detail) = &entry.detail {
        let line = Line::styled(clean(detail), HINT);
        out.lines
            .extend(wrap::wrap_indented(&Line::from("  "), line, 2, width));
    }
}

fn render_message(text: &str, width: u16) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            lines.push(Line::default());
            continue;
        }
        lines.extend(wrap::wrap_indented(
            &Line::default(),
            Line::from(clean(line)),
            0,
            width,
        ));
    }
    lines
}

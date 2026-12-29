use crate::{
    domain::update::{
        CURRENT, Release,
        notes::{Entry, Section},
    },
    external::update::{Offer, advisor::Advice},
    tui::{
        theme::{BOLD, HINT, accent, clean},
        widgets::wrap,
    },
};
use ratatui::text::{Line, Span};

const DEMO_FROM: &str = "1.3.1";
const DEMO_TAG: &str = "v1.4.0";
const DEMO_BODY: &str = "\
## [1.4.0](https://github.com/combinaut/ai-agent-orchestration/compare/v1.3.1...v1.4.0) (2026-12-28)

### Features

* **doctor:** run every available fix from Settings &gt; Doctor ([#352](https://github.com/combinaut/ai-agent-orchestration/issues/352)) ([4d542b0](https://github.com/combinaut/ai-agent-orchestration/commit/4d542b09810ebaff8bc48a2e782c65f219f577f7))
* **site:** add the project page and docs at orch.combinaut.com ([#345](https://github.com/combinaut/ai-agent-orchestration/issues/345)) ([60a708e](https://github.com/combinaut/ai-agent-orchestration/commit/60a708ef055e476828e222bff101dd278bb05f79))

### Bug Fixes

* **pr-tabs:** open the repo list at once and highlight the best match ([#351](https://github.com/combinaut/ai-agent-orchestration/issues/351)) ([a175d92](https://github.com/combinaut/ai-agent-orchestration/commit/a175d925d652d9490f307581bcab1f992d90c0ee))
* **setup:** skip named pipes and sockets in moved folders ([#349](https://github.com/combinaut/ai-agent-orchestration/issues/349)) ([66cd911](https://github.com/combinaut/ai-agent-orchestration/commit/66cd911f7bcf7535c978d723afaff697695de246))";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Document {
    headline: Option<(String, String)>,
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

    pub(super) fn from_offer(offer: &Offer) -> Self {
        let Some(release) = offer.release.as_ref().filter(|r| r.version() != CURRENT) else {
            return Self::message(offer.summary());
        };
        Self {
            headline: Some((CURRENT.into(), release.version().to_owned())),
            sections: release.notes().sections.clone(),
            notice: offer.notice.clone(),
            message: String::new(),
        }
    }

    pub(super) fn demo() -> Self {
        let release = Release::from_raw(DEMO_TAG.into(), Some(DEMO_BODY.into()));
        let mut doc = Self {
            headline: Some((DEMO_FROM.into(), release.version().to_owned())),
            sections: release.notes().sections.clone(),
            notice: None,
            message: String::new(),
        };
        doc.append_advice(&Advice {
            models: vec!["- models.claude: claude-opus-4-5 → claude-opus-4-6".into()],
            tools: vec!["- Herdr: 0.9.4 → 0.9.5\n    $ brew upgrade herdr".into()],
            commands: Vec::new(),
        });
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

    pub(super) fn render(&self, width: u16) -> Vec<Line<'static>> {
        if self.headline.is_none() && self.sections.is_empty() && self.message.is_empty() {
            return render_message("Checking for updates...", width);
        }
        let mut lines = Vec::new();
        if let Some((from, to)) = &self.headline {
            let title = Line::from(vec![
                Span::styled("Update available", BOLD.fg(accent())),
                Span::raw("  "),
                Span::styled(clean(&format!("{from} → {to}")), BOLD),
            ]);
            lines.extend(wrap::wrap_indented(&Line::default(), title, 0, width));
        } else if !self.message.is_empty() {
            lines.extend(render_message(&self.message, width));
        }
        for section in &self.sections {
            render_section(section, width, &mut lines);
        }
        if let Some(notice) = self
            .notice
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.extend(render_message(notice, width));
        }
        lines
    }
}

fn render_section(section: &Section, width: u16, out: &mut Vec<Line<'static>>) {
    if section.items.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push(Line::default());
    }
    if let Some(title) = &section.title {
        let mut spans = vec![Span::styled(clean(title), BOLD.fg(accent()))];
        if let Some(sub) = &section.subtitle {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(clean(sub), HINT));
        }
        out.extend(wrap::wrap_indented(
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

fn render_entry(entry: &Entry, width: u16, out: &mut Vec<Line<'static>>) {
    let mut spans = Vec::new();
    if let Some(scope) = &entry.scope {
        spans.push(Span::styled(format!("{}:", clean(scope)), BOLD));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::raw(clean(&entry.text)));
    if let Some(reference) = &entry.reference {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(clean(reference), HINT));
    }
    let prefix = Line::from(Span::styled("• ", HINT));
    out.extend(wrap::wrap_indented(&prefix, Line::from(spans), 2, width));
    if let Some(detail) = &entry.detail {
        let line = Line::styled(clean(detail), HINT);
        out.extend(wrap::wrap_indented(&Line::from("  "), line, 2, width));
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

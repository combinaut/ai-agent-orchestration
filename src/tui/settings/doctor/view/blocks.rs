use super::{clean, height};
use ratatui::widgets::Wrap;
use ratatui::{style::Stylize, text::Line, widgets::Paragraph};

pub(super) struct Block<'a> {
    pub(super) name: Line<'a>,
    pub(super) message: Option<(Paragraph<'a>, u16)>,
    pub(super) index: Option<usize>,
    pub(super) height: u16,
}

pub(super) fn text_width(width: u16) -> u16 {
    width.saturating_sub(8).max(1)
}

pub(super) fn blank() -> Block<'static> {
    Block {
        name: Line::default(),
        message: None,
        index: None,
        height: 1,
    }
}

pub(super) fn heading(text: &str) -> Block<'static> {
    Block {
        name: Line::from(format!("   {text}"))
            .fg(crate::tui::theme::accent())
            .bold(),
        message: None,
        index: None,
        height: 1,
    }
}

pub(super) fn entry(
    index: usize,
    mark: &str,
    name: &str,
    message: &str,
    width: u16,
) -> Block<'static> {
    let name = Line::from(vec![format!("     {mark} ").into(), clean(name).bold()]);
    if message.is_empty() {
        return Block {
            name,
            message: None,
            index: Some(index),
            height: 1,
        };
    }
    let lines = message
        .lines()
        .flat_map(|line| super::paths::wrap(Line::from(clean(line)), width))
        .collect::<Vec<_>>();
    let mut p = Paragraph::new(lines).wrap(Wrap { trim: true });
    if mark == "✓" {
        p = p.style(crate::tui::theme::HINT);
    }
    let msg_h = height(&p, width);
    Block {
        name,
        message: Some((p, msg_h)),
        index: Some(index),
        height: 1 + msg_h,
    }
}

pub(super) fn description(finding: &crate::domain::doctor::Finding) -> String {
    if finding.cleanup.is_empty() {
        return finding.message.clone();
    }
    finding
        .cleanup
        .iter()
        .map(crate::domain::doctor::Cleanup::description)
        .chain(
            finding
                .needs_you
                .iter()
                .map(|step| format!("Needs you · {step}")),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

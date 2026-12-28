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
    width.saturating_sub(4).max(1)
}

pub(super) fn blank() -> Block<'static> {
    Block {
        name: Line::default(),
        message: None,
        index: None,
        height: 1,
    }
}

pub(super) fn heading(text: &'static str) -> Block<'static> {
    Block {
        name: Line::from(text).bold(),
        message: None,
        index: None,
        height: 1,
    }
}

pub(super) fn entry(index: usize, name: &str, message: &str, width: u16) -> Block<'static> {
    let name = Line::from(vec!["   ".into(), clean(name).bold()]);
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
    let p = Paragraph::new(lines).wrap(Wrap { trim: true });
    let msg_h = height(&p, width);
    Block {
        name,
        message: Some((p, msg_h)),
        index: Some(index),
        height: 1 + msg_h,
    }
}

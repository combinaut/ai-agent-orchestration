use super::{clean, height};
use crate::tui::widgets::paragraph;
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
    let clean_msg = clean(message);
    if clean_msg.is_empty() {
        return Block {
            name,
            message: None,
            index: Some(index),
            height: 1,
        };
    }
    let p = paragraph(Line::from(clean_msg));
    let msg_h = height(&p, width);
    Block {
        name,
        message: Some((p, msg_h)),
        index: Some(index),
        height: 1 + msg_h,
    }
}

use super::{Button, Hits, Mode, Panel, button, clean, height};
use crate::tui::widgets::paragraph;
use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

struct Block<'a> {
    name: Line<'a>,
    message: Option<(ratatui::widgets::Paragraph<'a>, u16)>,
    index: Option<usize>,
    height: u16,
}

impl Panel {
    fn title(&self) -> &'static str {
        let count = self.problems();
        if self.job.is_some() {
            if self.asking {
                "Asking Claude…"
            } else {
                "Checking…"
            }
        } else if self.process.is_some() {
            "Running fixes…"
        } else if self.checks.is_empty() {
            "Checking…"
        } else if count == 0 {
            "All checks passed"
        } else {
            "Problems"
        }
    }

    fn blocks(&self, width: u16) -> Vec<Block<'static>> {
        let count = self.problems();
        let text_width = text_width(width);
        let mut blocks = vec![Block {
            name: Line::from(vec!["   ".into(), self.title().bold()]),
            message: None,
            index: Some(0),
            height: 1,
        }];
        for (i, c) in self.checks.iter().enumerate() {
            if i == count {
                blocks.push(blank());
                blocks.push(heading(" Passed"));
            } else if i > 0 || count > 0 {
                blocks.push(blank());
            }
            blocks.push(entry(i + 1, &c.name, &c.result.message, text_width));
        }
        blocks
    }

    pub(in crate::tui::settings) fn rows(&self, width: u16) -> u16 {
        if self.mode != Mode::Overview {
            return u16::MAX;
        }
        self.blocks(width)
            .into_iter()
            .map(|b| b.height)
            .fold(0, u16::saturating_add)
    }

    pub(super) fn overview(&self, frame: &mut Frame, area: Rect, hits: &mut Hits, focused: bool) {
        let blocks = self.blocks(area.width);
        let mut rows = Vec::with_capacity(blocks.len());
        let mut top = 0u16;
        let mut offset = 0;
        for block in blocks {
            let h = block.height;
            if block.index == Some(self.index) {
                offset = top.saturating_add(h).saturating_sub(area.height).min(top);
            }
            rows.push((block, top));
            top = top.saturating_add(h);
        }
        for (block, start) in rows {
            if start.saturating_add(block.height) <= offset {
                continue;
            }
            let y = area.y + start.saturating_sub(offset);
            if y >= area.bottom() {
                break;
            }
            let skip = offset.saturating_sub(start);
            let rect = Rect::new(
                area.x,
                y,
                area.width,
                (block.height - skip).min(area.bottom() - y),
            );
            self.render_block(frame, rect, hits, block, skip, focused);
        }
    }

    fn render_block(
        &self,
        frame: &mut Frame,
        rect: Rect,
        hits: &mut Hits,
        block: Block<'_>,
        skip: u16,
        focused: bool,
    ) {
        if skip == 0 {
            let width = self.line_width(rect.width, block.index);
            frame.render_widget(
                block.name,
                Rect {
                    width,
                    height: 1,
                    ..rect
                },
            );
        }
        if let Some((msg, msg_h)) = block.message {
            let msg_skip = skip.saturating_sub(1);
            let msg_y = rect.y + u16::from(skip == 0);
            let avail = rect.bottom().saturating_sub(msg_y);
            if avail > 0 && msg_h > msg_skip {
                let inset = 3.min(rect.width.saturating_sub(1));
                let msg_rect = Rect::new(
                    rect.x + inset,
                    msg_y,
                    text_width(rect.width),
                    avail.min(msg_h - msg_skip),
                );
                frame.render_widget(msg.scroll((msg_skip, 0)), msg_rect);
            }
        }
        if let Some(i) = block.index {
            let active = focused && i == self.index;
            self.paint_selection(frame, rect, hits, i, active, skip == 0);
        }
    }

    fn paint_selection(
        &self,
        frame: &mut Frame,
        rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
        top_visible: bool,
    ) {
        if top_visible {
            self.fix_button(frame, rect, hits, i, active);
        }
        if !active {
            return;
        }
        if top_visible && rect.width > 1 {
            frame.render_widget(Line::from("▸"), Rect::new(rect.x + 1, rect.y, 1, 1));
        }
        crate::tui::settings::screen::highlight(frame, rect);
    }

    fn fix_available(&self, i: usize) -> bool {
        let count = self.problems();
        count > 0 && i <= count && self.idle()
    }

    fn line_width(&self, width: u16, index: Option<usize>) -> u16 {
        if width < 46 && index.is_some_and(|i| self.fix_available(i)) && width > 13 {
            return width - 12;
        }
        width
    }

    fn fix_button(
        &self,
        frame: &mut Frame,
        mut rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
    ) {
        if !self.fix_available(i) {
            return;
        }
        let column = if rect.width < 46 {
            self.line_width(rect.width, Some(i))
        } else {
            29
        };
        if column == rect.width {
            return;
        }
        rect.x += column;
        rect.width = rect.width.saturating_sub(column);
        rect.height = 1;
        button(
            frame,
            rect,
            hits,
            if i == 0 { "[ Fix all ]" } else { "[ Fix ]" },
            Button::Fix(i),
            active,
        );
    }
}

fn text_width(width: u16) -> u16 {
    width.saturating_sub(4).max(1)
}

fn blank() -> Block<'static> {
    Block {
        name: Line::default(),
        message: None,
        index: None,
        height: 1,
    }
}

fn heading(text: &'static str) -> Block<'static> {
    Block {
        name: Line::from(text).bold(),
        message: None,
        index: None,
        height: 1,
    }
}

fn entry(index: usize, name: &str, message: &str, width: u16) -> Block<'static> {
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

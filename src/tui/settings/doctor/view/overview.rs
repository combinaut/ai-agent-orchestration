use super::blocks::{Block, blank, description, entry, heading, text_width};
use super::{Button, Hit, Hits, Mode, Panel};
use ratatui::{Frame, layout::Rect, text::Line};

impl Panel {
    fn title(&self) -> String {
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
        } else if self.checks.len() == 1 && self.problems() == 0 {
            "✓ 1 check passed"
        } else if self.problems() == 0 {
            return format!("✓ All {} checks passed", self.checks.len());
        } else {
            "Problems"
        }
        .into()
    }
    fn section(&self, i: usize, count: usize, manual: bool) -> Option<String> {
        if i == 0 && (!manual || self.job.is_some()) {
            return Some(self.title());
        }
        if i == count {
            return Some("Passed".into());
        }
        if manual && (i == 0 || super::super::fixes::Plan::can_fix(&self.checks[i - 1])) {
            return Some("Needs you".into());
        }
        None
    }

    fn blocks(&self, width: u16) -> Vec<Block<'static>> {
        let count = self.problems();
        let mut blocks = Vec::new();
        for (i, c) in self.checks.iter().enumerate() {
            let manual = i < count && !super::super::fixes::Plan::can_fix(c);
            let section = self.section(i, count, manual);
            if i < count || section.is_some() {
                blocks.push(blank());
            }
            if let Some(title) = section {
                blocks.push(heading(&title));
            }
            if i == 0 && count == 0 && self.job.is_none() {
                blocks.push(blank());
            }
            let mark = if i >= count {
                "✓"
            } else if manual {
                "!"
            } else {
                "✗"
            };
            let name = super::super::name(&c.name);
            let message = description(&c.result);
            blocks.push(entry(i + 1, mark, &name, &message, text_width(width)));
        }
        if self.checks.is_empty() {
            blocks.push(blank());
            blocks.push(heading(&self.title()));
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
            .fold(1, u16::saturating_add)
    }

    pub(super) fn overview(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        hits: &mut Hits,
        focused: bool,
    ) {
        let full = area;
        let area = Rect {
            height: area.height.saturating_sub(1),
            ..area
        };
        let (rows, top) = self.viewport(area);
        let offset = self.scroll;
        self.indicator(frame, full, offset, top);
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

    fn viewport(&mut self, area: Rect) -> (Vec<(Block<'static>, u16)>, u16) {
        let blocks = self.blocks(area.width);
        let mut rows = Vec::with_capacity(blocks.len());
        let mut top = 0u16;
        let mut offset = 0;
        for block in blocks {
            let h = block.height;
            if self.index > 1 && block.index == Some(self.index) {
                offset = top.saturating_add(h).saturating_sub(area.height).min(top);
            }
            rows.push((block, top));
            top = top.saturating_add(h);
        }
        let limit = top.saturating_sub(area.height);
        if self.selected_top != offset {
            self.selected_top = offset;
            self.scroll = offset;
        }
        self.scroll = self.scroll.min(limit);
        (rows, top)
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
            frame.render_widget(block.name, Rect { height: 1, ..rect });
        }
        if let Some((msg, msg_h)) = block.message {
            let msg_skip = skip.saturating_sub(1);
            let msg_y = rect.y + u16::from(skip == 0);
            let avail = rect.bottom().saturating_sub(msg_y);
            if avail > 0 && msg_h > msg_skip {
                let inset = 7.min(rect.width.saturating_sub(1));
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
            Self::paint_selection(frame, rect, hits, i, active, skip == 0);
        }
    }

    fn paint_selection(
        frame: &mut Frame,
        rect: Rect,
        hits: &mut Hits,
        i: usize,
        active: bool,
        top_visible: bool,
    ) {
        hits.push((rect, Hit::Doctor(Button::Select(i))));
        if !active {
            return;
        }
        if top_visible && rect.width > 1 {
            frame.render_widget(Line::from("▸"), Rect::new(rect.x + 1, rect.y, 1, 1));
        }
        frame.buffer_mut().set_style(
            rect,
            crate::tui::theme::active().remove_modifier(ratatui::style::Modifier::DIM),
        );
    }
}

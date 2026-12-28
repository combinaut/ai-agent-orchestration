use super::blocks::{Block, blank, entry, heading, text_width};
use super::{Button, Hit, Hits, Mode, Panel};
use ratatui::{Frame, layout::Rect, style::Stylize, text::Line};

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
            index: None,
            height: 1,
        }];
        for (i, c) in self.checks.iter().enumerate() {
            if i == count {
                blocks.push(blank());
                blocks.push(heading("   Passed"));
            } else if i > 0 || count > 0 {
                blocks.push(blank());
            }
            let fixable = super::super::fixes::Plan::can_fix(c);
            if i < count
                && !fixable
                && (i == 0 || super::super::fixes::Plan::can_fix(&self.checks[i - 1]))
            {
                blocks.push(heading("   Needs you"));
            }
            let name = super::super::name(&c.name);
            let message = description(&c.result);
            blocks.push(entry(i + 1, &name, &message, text_width));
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
        crate::tui::settings::screen::highlight(frame, rect);
    }
}
fn description(finding: &crate::domain::doctor::Finding) -> String {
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

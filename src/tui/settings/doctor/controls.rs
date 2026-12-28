use super::super::Hit;
use super::{Button, Mode, Panel};
use crate::tui::window;
use ratatui::{Frame, layout::Rect};

impl Panel {
    pub(in crate::tui::settings) fn controls(
        &self,
        frame: &mut Frame,
        area: Rect,
        hits: &mut Vec<(Rect, Hit)>,
        pending: bool,
    ) {
        let buttons = self.buttons(pending);
        let width = |label, primary| {
            u16::try_from(window::button(label, primary, true).width()).unwrap_or_default()
        };
        let total = buttons
            .iter()
            .map(|(label, primary, _)| width(label, *primary) + 2)
            .sum::<u16>()
            .saturating_sub(2);
        let mut x = area.x + area.width.saturating_sub(total) / 2;
        for (label, primary, hit) in buttons {
            let w = width(label, primary);
            if x + w > area.right() {
                break;
            }
            let rect = Rect::new(x, area.y, w, 1);
            frame.render_widget(window::button(label, primary, true), rect);
            hits.push((rect, hit));
            x += w + 2;
        }
    }

    fn buttons(&self, pending: bool) -> Vec<(&'static str, bool, Hit)> {
        let mut buttons = Vec::new();
        if self.mode == Mode::Preview && self.plan.runnable() {
            buttons.push(("Enter run", true, Hit::Doctor(Button::Run)));
        }
        if self.mode != Mode::Overview {
            buttons.push((
                if self.mode == Mode::Preview {
                    "Esc cancel"
                } else {
                    "Esc back"
                },
                false,
                Hit::Doctor(Button::Cancel),
            ));
            return buttons;
        }
        if self.fix_available(self.index) && self.index > 0 {
            buttons.push(("Enter fix", true, Hit::Doctor(Button::Fix(self.index))));
        }
        if self.fix_available(0) {
            buttons.push(("f fix all", buttons.is_empty(), Hit::Doctor(Button::Fix(0))));
        }
        if pending {
            buttons.push(("a apply", buttons.is_empty(), Hit::Apply));
        }
        buttons.push(("esc close", false, Hit::Close));
        buttons
    }
}

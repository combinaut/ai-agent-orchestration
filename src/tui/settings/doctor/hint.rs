use super::{Mode, Panel};
impl Panel {
    pub(in crate::tui::settings) fn hint(&self) -> String {
        if self.mode == Mode::Preview && self.plan.runnable() {
            return "Enter run · Esc cancel · ↑↓ scroll".into();
        }
        if self.mode != Mode::Overview {
            return "Esc back · ↑↓ scroll".into();
        }
        if self.checks.is_empty() {
            return "←→ tab · ↑↓ scroll · a Apply · / filter · Esc/q close".into();
        }
        let ai = if self.advice.is_empty() {
            "i ask AI"
        } else {
            "i advice"
        };
        let mut actions = vec!["←→ tab", "↑↓ select"];
        if self.idle() {
            if self.problems() > 0 {
                actions.extend(["Enter fix", "f fix all"]);
            }
            if self.ai {
                actions.push(ai);
            }
            actions.push("r recheck");
        }
        if self.has_log() {
            actions.push("l log");
        }
        actions.extend(["a Apply", "/ filter", "Esc/q close"]);
        actions.join(" · ")
    }
}

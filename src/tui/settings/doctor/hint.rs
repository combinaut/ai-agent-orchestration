use super::{Mode, Panel};
impl Panel {
    pub(in crate::tui::settings) fn hint(&self) -> String {
        if self.mode == Mode::Preview && self.plan.runnable() {
            return "Enter run  Esc back".into();
        }
        if self.mode != Mode::Overview {
            return "Esc back".into();
        }
        if self.checks.is_empty() {
            return "/ filter".into();
        }
        let ai = if self.advice.is_empty() {
            "i ask AI"
        } else {
            "i advice"
        };
        let mut actions = Vec::new();
        if self.idle() {
            if self.fix_available(self.index) {
                actions.push("Enter fix");
            }
            if self.fix_available(0) {
                actions.push("f fix all");
            }
            if self.ai {
                actions.push(ai);
            }
            actions.push("r recheck");
        }
        if self.has_log() {
            actions.push("l log");
        }
        actions.push("/ filter");
        actions.join(" · ")
    }
}

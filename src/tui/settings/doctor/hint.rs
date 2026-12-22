use super::{Mode, Panel};
impl Panel {
    pub(in crate::tui::settings) fn hint(&self) -> String {
        if self.mode == Mode::Preview && self.plan.runnable() {
            return "Enter Run   Esc Cancel   ↑↓ Scroll".into();
        }
        if self.mode != Mode::Overview {
            return "Esc Back   ↑↓ Scroll".into();
        }
        if self.checks.is_empty() {
            return "a Apply · ↑↓ scroll · ←→ tabs · q close".into();
        }
        let ai = if self.advice.is_empty() {
            "i Ask AI"
        } else {
            "i Advice"
        };
        let mut actions = vec!["←→ Tab", "↑↓ Select"];
        if self.idle() {
            if self.problems() > 0 {
                actions.extend(["Enter Fix", "f Fix all"]);
            }
            if self.ai {
                actions.push(ai);
            }
            actions.push("r Recheck");
        }
        if self.has_log() {
            actions.push("l Log");
        }
        actions.push("q Close");
        actions.join("   ")
    }
}

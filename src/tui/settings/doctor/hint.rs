use super::{Mode, Panel};
impl Panel {
    pub(in crate::tui::settings) fn hint(&self) -> String {
        if self.mode == Mode::Preview && self.plan.wait {
            return "Pause, then press Enter again".into();
        }
        if self.mode == Mode::Result {
            return "↑↓ scroll · PgUp/PgDn page · l log".into();
        }
        if self.mode != Mode::Overview {
            return "↑↓ scroll · PgUp/PgDn page".into();
        }
        if self.checks.is_empty() {
            return "/ filter".into();
        }
        let ai = if self.advice.is_empty() {
            "i ask AI"
        } else {
            "i advice"
        };
        let mut actions = vec!["↑↓ select", "PgUp/PgDn scroll"];
        if self.idle() {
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

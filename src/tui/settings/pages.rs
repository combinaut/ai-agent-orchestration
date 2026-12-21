use super::{App, Focus, TABS, Tab};
impl App {
    pub(super) fn visit(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = Focus::Browse;
        self.index = 0;
        self.query = None;
        self.notice.clear();
        self.refresh();
    }

    pub(super) fn switch(&mut self, right: bool) {
        let offset = if right { 1 } else { TABS.len() - 1 };
        self.visit(TABS[(self.tab as usize + offset) % TABS.len()].0);
    }

    pub(in crate::tui) fn editor(&mut self) {
        self.open_editor = false;
        self.notice = crate::external::popup::edit(&self.store.path)
            .err()
            .map_or_else(String::new, |e| e.to_string());
        self.refresh();
    }
}

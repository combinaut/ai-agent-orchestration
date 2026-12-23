use super::{App, Focus, TABS, Tab};
impl App {
    pub(super) fn update_open(&self) -> bool {
        self.tab == Tab::Update && self.query.is_none()
    }
    pub(in crate::tui) fn poll_update(&mut self) -> bool {
        self.update.poll() && self.update_open()
    }
    pub(super) fn visit(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = Focus::Browse;
        self.index = 0;
        self.query = None;
        self.notice.clear();
        self.refresh();
        if tab == Tab::Sidebar {
            self.notice = self.sidebar.open();
        }
        if tab == Tab::StatusLine && self.doctor.live {
            self.status_values = crate::external::statusline::Preview::probe();
        }
        if tab == Tab::Update && self.doctor.live {
            self.update.open();
        }
        if tab == Tab::Doctor {
            self.doctor.open();
        }
    }

    pub(super) fn switch(&mut self, right: bool) {
        let offset = if right { 1 } else { TABS.len() - 1 };
        self.visit(TABS[(self.tab as usize + offset) % TABS.len()].0);
    }

    pub(in crate::tui) fn editor(&mut self) {
        self.open_editor = false;
        self.notice = self
            .store
            .edit()
            .err()
            .map_or_else(String::new, |e| e.to_string());
        self.refresh();
    }
}

pub(super) fn visible_tabs(active: Tab, width: u16) -> Vec<(Tab, &'static str, u16)> {
    let mut remaining = width;
    TABS[first_tab(active, width)..]
        .iter()
        .map_while(|&(tab, name)| {
            let width = tab_width(name);
            if width > remaining && tab != active {
                return None;
            }
            let width = width.min(remaining);
            remaining -= width;
            Some((tab, name, width))
        })
        .collect()
}

fn tab_width(name: &str) -> u16 {
    u16::try_from(name.len() + 2).unwrap_or_default()
}

fn first_tab(active: Tab, width: u16) -> usize {
    let mut start = 0;
    let end = active as usize;
    while start < end
        && TABS[start..=end]
            .iter()
            .map(|(_, name)| tab_width(name))
            .sum::<u16>()
            > width
    {
        start += 1;
    }
    start
}

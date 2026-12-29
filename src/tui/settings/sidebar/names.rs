use super::{App, Page, Panel, Result};
use crate::{
    domain::agents::name_format::NameFormat,
    tui::settings::{Editor, Focus, Row, rows::Item},
};

impl Panel {
    pub(super) fn preview_name(&self, name: &str, preview: Option<&NameFormat>) -> String {
        if name.starts_with("PR::") || name == "Coordinator" {
            return name.into();
        }
        preview
            .and_then(|format| self.format.read(name).map(|area| format.show(&area)))
            .unwrap_or_else(|| name.into())
    }

    pub(super) fn name_count(page: Page) -> usize {
        if page == Page::Order { 2 } else { 0 }
    }

    pub(super) fn name_index(&self) -> Option<usize> {
        self.index
            .checked_sub(self.architect_count(Page::Order))
            .filter(|i| *i < Self::name_count(Page::Order))
    }
}

#[test]
fn preview_keeps_reserved_labels() {
    let mut panel = Panel::default();
    let preview = NameFormat::parse(">>{name}", "/").unwrap();
    for (format, label) in [("PR::{name}", "PR::Reviewer"), ("Co{name}", "Coordinator")] {
        panel.format = NameFormat::parse(format, "::").unwrap();
        assert_eq!(panel.preview_name(label, Some(&preview)), label);
    }
}

impl App {
    pub(super) fn name_row(&self) -> Option<Row> {
        if self.page != Page::Order {
            return None;
        }
        self.visible().get(self.sidebar.name_index()?).copied()
    }

    pub(in crate::tui::settings) fn sidebar_items(&self, width: u16) -> (Vec<Item>, usize) {
        if self.page != Page::Order {
            return self.sidebar.items(self.page, width, vec![], None);
        }
        let rows = self.visible();
        let start = self.sidebar.architect_count(Page::Order);
        let column = if width < 50 { 19 } else { 39 };
        let items = rows
            .iter()
            .enumerate()
            .map(|(i, row)| Item::pair(Some(start + i), row.name, column, self.display(*row)))
            .collect();
        let preview = self.name_preview(&rows);
        self.sidebar
            .items(self.page, width, items, preview.as_ref())
    }

    fn name_preview(&self, rows: &[Row]) -> Option<NameFormat> {
        let Focus::Edit(active, Editor::Text(input)) = &self.focus else {
            return None;
        };
        let value = |row: Row| {
            if row.setting.key == active.setting.key {
                input.value()
            } else {
                self.draft.value(row.setting)
            }
        };
        NameFormat::parse(value(rows[0]), value(rows[1])).ok()
    }

    pub(in crate::tui::settings) fn save_name(&mut self, row: Row) -> Result<()> {
        let mut draft = self.draft.clone();
        draft.pending.clear();
        for setting in self.draft.changed() {
            if setting.key != row.setting.key {
                draft.revert(setting);
            }
        }
        self.draft.revert(row.setting);
        self.notice = self.store.save(&mut draft)?.into();
        self.store.reload(&mut self.draft)
    }
}

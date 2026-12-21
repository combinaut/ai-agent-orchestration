use super::{App, Row, Tab};
impl Row {
    pub(super) fn off(self, enabled: &str) -> bool {
        self.tab == Tab::Models
            && self.section != "Tools"
            && !enabled
                .split(',')
                .any(|p| p.eq_ignore_ascii_case(self.section))
    }
}
impl App {
    pub(super) fn visible(&self) -> Vec<Row> {
        if let Some(query) = &self.query {
            let q = query.value().to_lowercase();
            return self
                .rows
                .iter()
                .copied()
                .filter(|r| r.setting.key.contains(&q) || r.name.to_lowercase().contains(&q))
                .collect();
        }
        let mut rows: Vec<_> = self
            .rows
            .iter()
            .copied()
            .filter(|r| r.tab == self.tab)
            .collect();
        if self.tab == Tab::Models {
            let enabled = self.draft.enabled();
            rows.sort_by_key(|r| r.off(&enabled));
        }
        rows
    }
}

impl App {
    pub(super) fn title(&self, row: Row, title: &str) -> String {
        if row.tab != Tab::Models || self.query.is_some() {
            return title.into();
        }
        let suffix = if row.off(&self.draft.enabled()) {
            " · off"
        } else {
            ""
        };
        format!("{title}{suffix}")
    }
}

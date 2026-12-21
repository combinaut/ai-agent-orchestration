mod catalog;
mod doctor;
mod editor;
mod footer;
mod help;
mod input;
mod listing;
mod mouse;
mod pages;
mod rows;
mod screen;
mod sidebar;
mod status;
use super::window;
use crate::domain::settings::{Error, Kind, Result, Setting, Store, edit::Draft};
use editor::Editor;
use ratatui::layout::Rect;
use std::process::ExitCode;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Sidebar,
    StatusLine,
    Panels,
    Models,
    SourceControl,
    Doctor,
    Update,
    Advanced,
}

const TABS: [(Tab, &str); 8] = [
    (Tab::Sidebar, "Sidebar"),
    (Tab::StatusLine, "Status line"),
    (Tab::Panels, "Panels"),
    (Tab::Models, "Models"),
    (Tab::SourceControl, "Source control"),
    (Tab::Doctor, "Doctor"),
    (Tab::Update, "Update"),
    (Tab::Advanced, "Advanced"),
];

#[derive(Clone, Copy)]
struct Row {
    tab: Tab,
    section: &'static str,
    setting: &'static Setting,
    name: &'static str,
}

enum Focus {
    Browse,
    Filter,
    Edit(Row, Editor),
    Close,
    Exit,
}
#[derive(Clone, Copy)]
enum Hit {
    Doctor(doctor::Button),
    Tab(Tab),
    Row(usize),
    Open,
}

pub(super) struct App {
    tab: Tab,
    focus: Focus,
    query: Option<tui_input::Input>,
    index: usize,
    rows: Vec<Row>,
    draft: Draft,
    store: Box<dyn Store>,
    blocks: status::Blocks,
    status_values: crate::external::statusline::Preview,
    notice: String,
    error: String,
    hits: Vec<(Rect, Hit)>,
    update: super::update::App,
    sidebar: sidebar::Panel,
    doctor: doctor::Panel,
    ready: bool,
    pub(super) open_editor: bool,
}

pub(crate) fn run(store: Box<dyn Store>, draft: Draft) -> ExitCode {
    let mut app = App::new(store, draft);
    app.doctor.live = true;
    match crate::external::sidebar::Session::for_popup() {
        Ok(session) => {
            app.sidebar.session = session;
            app.notice = app.sidebar.open();
        }
        Err(e) => app.notice = format!("Sidebar: {e}"),
    }
    match window::run(&mut app) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("orch: {e}");
            ExitCode::FAILURE
        }
    }
}

impl App {
    fn new(store: Box<dyn Store>, draft: Draft) -> Self {
        let mut app = Self {
            tab: Tab::Sidebar,
            sidebar: sidebar::Panel::default(),
            focus: Focus::Browse,
            query: None,
            index: 0,
            rows: catalog::rows(),
            draft,
            store,
            blocks: vec![],
            status_values: crate::external::statusline::Preview::default(),
            notice: String::new(),
            error: String::new(),
            hits: vec![],
            update: super::update::App::default(),
            doctor: doctor::Panel::default(),
            ready: false,
            open_editor: false,
        };
        app.visit(Tab::Sidebar);
        app
    }

    pub(super) fn refresh(&mut self) {
        if matches!(self.focus, Focus::Edit(..)) {
            return;
        }
        self.error = self
            .store
            .reload(&mut self.draft)
            .err()
            .map_or_else(String::new, |e| format!("ERROR: {e}"));
        if let Some(row) = self.rows.iter().find(|r| r.tab == Tab::StatusLine) {
            let value = self.draft.value(row.setting);
            let active = self.blocks.iter().filter_map(|&(b, on)| on.then_some(b));
            if self.blocks.is_empty() || !active.eq(value.split(',').filter(|s| !s.is_empty())) {
                self.blocks = status::order(value);
            }
        }
    }

    fn current(&self) -> Option<Row> {
        let index = if self.status_open() { 0 } else { self.index };
        self.visible().get(index).copied()
    }

    fn status_open(&self) -> bool {
        self.tab == Tab::StatusLine && self.query.is_none()
    }

    fn stage(&mut self, row: Row, value: &str) -> Result<()> {
        let mut updated = self.draft.clone();
        self.store.reload(&mut updated)?;
        if self.draft.value(row.setting) != updated.value(row.setting) {
            return Err(Error(
                "changed in the file while you edited. Press Esc and reopen it.".into(),
            ));
        }
        updated.stage(row.setting, value)?;
        self.draft = updated;
        if row.tab == Tab::Models {
            self.notice = self.draft.missing_models();
        }
        Ok(())
    }

    fn save(&mut self, status: bool) -> Result<()> {
        self.notice = self.store.save(&mut self.draft, status)?.into();
        if matches!(self.focus, Focus::Close) {
            self.focus = Focus::Exit;
        }
        Ok(())
    }

    pub(super) fn finished(&self) -> bool {
        matches!(self.focus, Focus::Exit)
    }
    pub(super) fn ready(&mut self) {
        self.ready = true;
    }
}

#[cfg(test)]
mod tests;

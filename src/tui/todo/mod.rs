pub(super) use edit::{reminder, tomorrow};
mod edit;
mod input;
mod item;
mod screen;
use super::window::{self, Panel};
use crate::{
    external::todo::Store,
    todo::{Error, editor::Editor, follow::Row},
};
use crossterm::event::{Event, KeyCode as Key};
use item::Item;
use ratatui::{Frame, layout::Rect};
use std::{
    io,
    process::ExitCode,
    time::{Duration, Instant},
};

enum Mode {
    List,
    Answer(Editor),
    Remind(Row, Option<String>),
}
impl Mode {
    fn row(&self) -> Option<&Row> {
        match self {
            Self::List => None,
            Self::Answer(e) => Some(&e.row),
            Self::Remind(r, _) => Some(r),
        }
    }
}

#[derive(Clone, Copy)]
enum Hit {
    Select(usize),
    Act(usize, Key),
    Edit(Key),
    Show,
    Close,
}

struct App {
    format: crate::domain::agents::name_format::NameFormat,
    store: Store,
    items: Vec<Item>,
    index: usize,
    open: usize,
    hidden: usize,
    show: bool,
    mode: Mode,
    gone: bool,
    status: String,
    digits: String,
    last_input: Instant,
    last_read: Instant,
    hits: Vec<(Rect, Hit)>,
    top: usize,
    track: bool,
}

pub(crate) fn run(store: Store) -> io::Result<ExitCode> {
    let mut app = App {
        format: crate::external::settings::name_format(),
        store,
        items: vec![],
        index: 0,
        open: 0,
        hidden: 0,
        show: false,
        mode: Mode::List,
        gone: false,
        status: String::new(),
        digits: String::new(),
        last_input: Instant::now(),
        last_read: Instant::now(),
        hits: vec![],
        top: 0,
        track: true,
    };
    app.reload();
    let session = (!app.store.is_demo()).then_some("todo");
    window::show(session, &mut app)
}

impl App {
    fn reload(&mut self) {
        self.last_read = Instant::now();
        if let Err(e) = self.load() {
            self.status = e.to_string();
        }
    }

    fn load(&mut self) -> Result<(), Error> {
        let rows = self.store.rows()?;
        self.hidden = rows.iter().filter(|(_, t)| t.is_some()).count();
        self.open = rows.len() - self.hidden;
        self.show &= self.hidden > 0;
        let mut items: Vec<_> = rows
            .into_iter()
            .filter(|(_, t)| self.show || t.is_none())
            .map(|(row, later)| Item::wait(row, later, &self.store))
            .collect();
        items.extend(self.store.queued()?.iter().filter_map(Item::queued));
        let selected = self.items.get(self.index).map(|r| &r.row);
        let target = self.mode.row().or(selected);
        let found = target.and_then(|r| {
            items
                .iter()
                .position(|item| item.row.id == r.id && item.row.generation == r.generation)
        });
        self.index = found.unwrap_or_else(|| self.index.min(items.len().saturating_sub(1)));
        if found.is_none() && self.mode.row().is_some() {
            self.missing(&mut items);
        }
        self.items = items;
        Ok(())
    }

    fn missing(&mut self, items: &mut Vec<Item>) {
        if let Mode::Answer(e) = &self.mode {
            self.gone = true;
            self.status = "that item is gone; Esc cancels the answer".into();
            items.insert(self.index, Item::wait(e.row.clone(), None, &self.store));
        } else {
            self.mode = Mode::List;
            self.status = "that item is gone".into();
        }
    }
}

impl Panel for App {
    fn draw(&mut self, f: &mut Frame) {
        self.paint(f);
    }
    fn tick(&mut self) -> bool {
        if self.show
            && self.last_input.elapsed() > Duration::from_secs(30)
            && matches!(self.mode, Mode::List)
        {
            self.show = false;
            self.reload();
        } else if self.last_read.elapsed() >= Duration::from_secs(3) {
            self.reload();
        }
        self.store.report(self.open);
        false
    }
    fn event(&mut self, event: &Event) -> bool {
        self.last_input = Instant::now();
        match self.input(event) {
            Ok(close) => close,
            Err(e) => {
                self.status = e.to_string();
                false
            }
        }
    }
}

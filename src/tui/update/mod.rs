mod document;
mod input;
mod screen;
mod work;
use crate::{
    external::{
        doctor::Probes,
        update::{
            self, Offer,
            advisor::{self, Advice},
            job::{Job, Request},
            state,
        },
    },
    tui::window,
};
use crossterm::event::KeyCode as Key;
use document::Document;
use ratatui::layout::Rect;
use std::{
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    thread::{self, JoinHandle},
};

type Opener = Box<dyn FnMut(&str) -> Result<(), String>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::tui) enum Hit {
    Key(Key),
    Link(String),
}

#[derive(Default)]
pub(super) struct App {
    id: String,
    tag: Option<String>,
    doc: Document,
    demo_offer: Option<PathBuf>,
    check: Option<JoinHandle<io::Result<Offer>>>,
    advice: Option<JoinHandle<Advice>>,
    probes: Probes,
    commands: Vec<Vec<String>>,
    job: Option<Job>,
    mode: Mode,
    scroll: u16,
    page_height: u16,
    hits: Vec<(Rect, Hit)>,
    picker: Picker,
    status: String,
    pending: bool,
    finished: bool,
    opener: Option<Opener>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Tab,
    Popup,
    Demo,
}

pub(crate) fn run(demo: bool, demo_offer: Option<&Path>) -> io::Result<ExitCode> {
    let mut app = App::default().standalone(demo);
    app.demo_offer = demo_offer.map(Path::to_path_buf);
    window::show((!demo).then_some("update"), &mut app)
}

impl App {
    fn standalone(mut self, demo: bool) -> Self {
        self.mode = if demo { Mode::Demo } else { Mode::Popup };
        self
    }

    pub(super) fn open(&mut self) {
        if self.check.is_some() || self.job.is_some() || self.finished {
            return;
        }
        self.scroll = 0;
        self.tag = None;
        self.doc = Document::message("Checking for updates...");
        if self.mode == Mode::Demo {
            match document::demo::load(self.demo_offer.as_deref()) {
                Ok((tag, doc)) => {
                    self.tag = Some(tag);
                    self.doc = doc;
                }
                Err(e) => self.doc = Document::message(e.to_string()),
            }
            return;
        }
        match update::identity() {
            Err(e) => self.doc = Document::message(e.to_string()),
            Ok(id) => {
                self.id.clone_from(&id);
                let popup = self.mode == Mode::Popup;
                self.check = Some(if popup {
                    thread::spawn(move || state::offer(&id))
                } else {
                    thread::spawn(update::check)
                });
            }
        }
    }

    fn checked(&mut self, result: io::Result<Offer>) {
        let offer = match result {
            Err(e) => {
                self.doc = Document::message(e.to_string());
                return;
            }
            Ok(offer) => offer,
        };
        let popup = self.mode == Mode::Popup;
        self.doc = Document::from_offer(&offer);
        self.tag = offer.release.map(|r| r.tag_name);
        if popup && let Some(tag) = self.tag.clone() {
            let probes = self.probes.clone();
            let id = self.id.clone();
            self.advice = Some(thread::spawn(move || {
                advisor::for_release(probes, &id, &tag)
            }));
        }
    }

    fn advised(&mut self, advice: Advice) {
        self.doc.append_advice(&advice);
        self.commands = advice.commands;
        if self.pending {
            self.apply();
        }
    }

    pub(super) fn offered(&self) -> bool {
        self.tag.is_some() && !self.pending
    }

    fn valid(&mut self) -> bool {
        if self.finished || self.mode == Mode::Demo || self.id.is_empty() {
            return true;
        }
        if update::identity().is_ok_and(|id| id == self.id) {
            return true;
        }
        self.finished = true;
        self.probes.close();
        self.advice = None;
        self.check = None;
        self.tag = None;
        self.pending = false;
        self.picker = Picker::Closed;
        self.doc =
            Document::message("The installation or settings changed. Close and reopen this popup.");
        false
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.probes.close();
    }
}

#[cfg(test)]
pub(super) fn demo_offer() -> App {
    let mut app = App::default().standalone(true);
    app.open();
    app
}

#[cfg(test)]
impl App {
    pub(super) fn set_opener(&mut self, open: impl FnMut(&str) -> Result<(), String> + 'static) {
        self.opener = Some(Box::new(open));
    }

    pub(super) fn tab_mode(&mut self) {
        self.mode = Mode::Tab;
    }
}

#[derive(Default)]
enum Picker {
    #[default]
    Closed,
    Open(Option<String>),
}

#[cfg(test)]
mod link_tests;
#[cfg(test)]
mod tests;

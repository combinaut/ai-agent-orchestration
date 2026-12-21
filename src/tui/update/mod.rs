mod input;
mod screen;
mod work;
use crate::{
    domain::update::Release,
    external::{
        doctor::Probes,
        update::{
            self,
            advisor::{self, Advice},
            job::{Job, Request},
            state,
        },
    },
    tui::window,
};
use crossterm::event::KeyCode as Key;
use ratatui::layout::Rect;
use std::fmt::Write as _;
use std::{
    io,
    process::ExitCode,
    thread::{self, JoinHandle},
};

#[derive(Default)]
pub(super) struct App {
    id: String,
    tag: Option<String>,
    text: String,
    check: Option<JoinHandle<io::Result<Option<Release>>>>,
    advice: Option<JoinHandle<Advice>>,
    probes: Probes,
    commands: Vec<Vec<String>>,
    job: Option<Job>,
    mode: Mode,
    scroll: u16,
    hits: Vec<(Rect, Key)>,
    picker: Picker,
    status: String,
    pending: bool,
    finished: bool,
}
#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Tab,
    Popup,
    Demo,
}
pub(crate) fn run(demo: bool) -> io::Result<ExitCode> {
    let mut app = App::default().standalone(demo);
    window::show("update", &mut app)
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
        self.text = "Checking for updates...".into();
        if self.mode == Mode::Demo {
            self.tag = Some("demo".into());
            self.text = "New version: 2 new changes\n- Check orchestration health\n- Review tool upgrades\n\nNewer models:\n- Example model → new model\n\nTool updates (included in Update now):\n- Example tool".into();
            return;
        }
        match update::identity() {
            Err(e) => self.text = e.to_string(),
            Ok(id) => {
                self.id.clone_from(&id);
                let popup = self.mode == Mode::Popup;
                self.check = Some(if popup {
                    thread::spawn(move || state::offer(&id))
                } else {
                    thread::spawn(|| update::check(10))
                });
            }
        }
    }

    fn checked(&mut self, result: io::Result<Option<Release>>) {
        let release = match result {
            Err(e) => {
                self.text = e.to_string();
                return;
            }
            Ok(None) => {
                self.text = update::CURRENT.into();
                return;
            }
            Ok(Some(r)) => r,
        };
        let popup = self.mode == Mode::Popup;
        self.text = release.summary(if popup { 5 } else { 8 });
        self.tag = Some(release.tag_name);
        if popup {
            let probes = self.probes.clone();
            let id = self.id.clone();
            let tag = self.tag.clone().unwrap_or_default();
            self.advice = Some(thread::spawn(move || {
                advisor::for_release(probes, &id, &tag)
            }));
        }
    }
    fn advised(&mut self, advice: Advice) {
        for (title, lines) in [
            ("Newer models:", advice.models),
            ("Tool updates (included in Update now):", advice.tools),
        ] {
            if !lines.is_empty() {
                let _ = write!(self.text, "\n\n{title}\n{}", lines.join("\n"));
            }
        }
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
        self.text = "The installation or settings changed. Close and reopen this popup.".into();
        false
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.probes.close();
    }
}

#[derive(Default)]
enum Picker {
    #[default]
    Closed,
    Open(Option<String>),
}

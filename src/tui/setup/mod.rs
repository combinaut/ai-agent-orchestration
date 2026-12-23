mod done;
mod input;
mod lines;
mod questions;
use questions::Question;
mod plan;
mod recovery;
mod rows;
#[cfg(test)]
mod tests;
mod view;

use super::{theme, widgets, window};
use crate::{
    domain::setup::{
        Action, Error,
        tools::{Form, TOOLS},
    },
    external::setup::{Session, detect},
};
use crossterm::{
    event::{self, Event, KeyCode as Key, KeyEvent, KeyModifiers},
    execute, terminal,
};
use plan::Group;
use ratatui::{DefaultTerminal, Frame, widgets::ListState};
use rustix::termios::{QueueSelector, tcflush};
use std::{
    io,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tui_input::Input;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Ask(usize),
    Plan,
    Install,
    Done,
    Exit,
}

#[derive(PartialEq, Eq)]
enum Confirmation {
    None,
    Stop,
}
struct App {
    stage: Stage,
    form: Form,
    list: ListState,
    other: Option<String>,
    initial: String,
    editing: bool,
    groups: Vec<Group>,
    current: usize,
    confirm: Confirmation,
    backup: Option<String>,
    note: &'static str,
    ready: bool,
    start: bool,
    error: String,
    logins: Vec<rows::Login>,
    finish: Vec<String>,
    summary: String,
    refusals: Vec<String>,
    hits: Vec<(ratatui::layout::Rect, usize)>,
}

impl App {
    fn new(form: Form, actions: &[Action], linked: usize) -> Self {
        Self {
            stage: Stage::Ask(0),
            form,
            list: ListState::default().with_selected(Some(0)),
            other: None,
            initial: String::new(),
            editing: false,
            groups: plan::groups(actions),
            current: 0,
            confirm: Confirmation::None,
            backup: None,
            note: "",
            ready: false,
            start: false,
            error: String::new(),
            logins: vec![],
            finish: vec![],
            summary: plan::summary(actions, linked),
            refusals: plan::refusals(actions),
            hits: vec![],
        }
    }
    fn visit(&mut self, stage: Stage) {
        self.stage = stage;
        self.list.select(Some(0));
        self.other = None;
        self.initial = match self.active() {
            Some(Question::Setting(i)) => self.form.fields[i].text.clone(),
            _ => String::new(),
        };
        self.editing = false;
        self.hits.clear();
        self.error.clear();
    }
}

pub(crate) fn run(session: &mut Session) -> Result<ExitCode, Error> {
    let first = session.facts.manifest.is_none();
    let form = Form::new(&session.config, detect(&session.facts), first)?;
    let mut app = App::new(
        form,
        &crate::domain::setup::plan(&session.facts),
        plan::linked(&session.facts),
    );
    app.configure(session);
    let stop = window::signals()?;
    let (screen, mut term) = window::Screen::enter()?;
    match drive(&mut app, session, &mut term, &stop) {
        Err(Error::Io(e))
            if e.kind() == io::ErrorKind::Interrupted || e.raw_os_error() == Some(5) =>
        {
            Ok(ExitCode::from(143))
        }
        result => {
            result?;
            drop((term, screen));
            if !app.finish.is_empty() {
                crate::external::setup::radar_choice(&session.facts, true)?;
            }
            if app.start {
                start_after_setup(&app, &session.facts.layout.home)?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn start_after_setup(app: &App, home: &std::path::Path) -> Result<(), Error> {
    use crate::external::setup::start;
    if gemini_enabled(&app.form) {
        start::gemini_onboarding(home)?;
    }
    let steps: Vec<_> = app
        .logins
        .iter()
        .map(|l| (l.label, l.program, l.args))
        .collect();
    start::run_logins(&steps)?;
    start::start()
}

fn gemini_enabled(form: &Form) -> bool {
    TOOLS
        .iter()
        .zip(form.enabled)
        .any(|(tool, enabled)| tool.id == "gemini" && enabled)
}

fn drive(
    app: &mut App,
    session: &mut Session,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
) -> Result<(), Error> {
    let parent = rustix::process::getppid();
    execute!(io::stdout(), terminal::BeginSynchronizedUpdate)?;
    term.draw(|f| app.draw(f))?;
    tcflush(io::stdin(), QueueSelector::IFlush).map_err(io::Error::from)?;
    execute!(io::stdout(), terminal::EndSynchronizedUpdate)?;
    app.ready = true;
    let mut config = session.config.clone();
    while app.stage != Stage::Exit {
        if stop.load(Ordering::Relaxed)
            || parent != rustix::process::getppid()
            || !window::connected()
        {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let previous = app.stage;
        app.event(&event::read()?);
        if app.stage == Stage::Plan && previous != Stage::Plan {
            recovery::preview(app, session, &mut config);
        }
        if app.stage == Stage::Install {
            recovery::apply(app, session, &mut config, term, stop)?;
            recovery::discard_input()?;
        }
        if app.stage != Stage::Exit {
            term.draw(|f| app.draw(f))?;
        }
    }
    Ok(())
}

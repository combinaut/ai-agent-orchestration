mod done;
mod gauge;
mod input;
mod lines;
mod plan;
mod questions;
mod recovery;
mod rows;
mod startup;
#[cfg(test)]
mod tests;
mod verify;
pub(super) mod view;
use super::{theme, widgets, window};
use crate::{
    domain::setup::{
        Action, Error,
        tools::{Form, TOOLS},
    },
    external::setup::{Session, detect},
};
use crossterm::{
    event::{Event, KeyCode as Key, KeyEvent, KeyModifiers},
    execute, terminal,
};
use plan::Group;
use questions::Question;
use ratatui::{DefaultTerminal, Frame, widgets::ListState};
use std::{
    io,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
};
use tui_input::Input;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Ask(usize),
    Plan,
    Install,
    Verify,
    Done,
    Exit,
}
#[derive(PartialEq, Eq)]
enum Confirmation {
    None,
    Stop,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum InstallAttempt {
    Pending,
    Started,
    Applied,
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
    notes: Vec<&'static str>,
    ready: bool,
    outcome: startup::Outcome,
    install_attempt: InstallAttempt,
    error: String,
    logins: Vec<rows::Login>,
    finish: Vec<String>,
    done_scroll: done::Scroll,
    progress: Vec<String>,
    completion: Option<String>,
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
            notes: vec![],
            ready: false,
            outcome: startup::Outcome::Stopped,
            install_attempt: InstallAttempt::Pending,
            error: String::new(),
            logins: vec![],
            finish: vec![],
            done_scroll: done::Scroll::default(),
            progress: vec![],
            completion: None,
            summary: plan::summary(actions, linked),
            refusals: plan::refusals(actions),
            hits: vec![],
        }
    }
    fn visit(&mut self, stage: Stage) {
        if stage == Stage::Done {
            self.outcome = startup::Outcome::Finished;
        }
        self.stage = stage;
        self.list.select(Some(0));
        self.done_scroll = done::Scroll::default();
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
pub(crate) fn run(links: bool, adapter: Option<String>) -> Result<ExitCode, Error> {
    let stop = window::signals()?;
    crate::external::setup::child::watch_downloads(true)?;
    let session = Session::open(links, adapter);
    if stop.load(Ordering::Relaxed) || !window::connected() {
        return Ok(startup::stopped(None));
    }
    let session = &mut session?;
    let mut app = startup::prepare(session)?;
    let (mut screen, mut term) = window::Screen::enter()?;
    let result = drive(&mut app, session, &mut term, &stop, &mut screen.0);
    drop((term, screen));
    match result {
        Err(Error::Io(e))
            if e.kind() == io::ErrorKind::Interrupted || e.raw_os_error() == Some(5) =>
        {
            Ok(startup::stopped(Some(&e)))
        }
        result => {
            result?;
            if app.outcome == startup::Outcome::Stopped {
                return Ok(startup::stopped(None));
            }
            if app.install_attempt == InstallAttempt::Applied {
                crate::external::setup::radar_choice(&session.facts, true)?;
            }
            app.print_completion();
            if app.outcome == startup::Outcome::Start {
                startup::run(&app, &session.facts.layout.home)?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}
fn drive(
    app: &mut App,
    session: &mut Session,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut window::Input,
) -> Result<(), Error> {
    let parent = rustix::process::getppid();
    execute!(io::stdout(), terminal::BeginSynchronizedUpdate)?;
    term.draw(|f| app.draw(f))?;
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
        let Some(event) = startup::poll(app, term, input)? else {
            continue;
        };
        let previous = app.stage;
        app.event(&event);
        if app.stage == Stage::Plan && previous != Stage::Plan {
            recovery::preview(app, session, &mut config);
        }
        if app.stage == Stage::Install {
            recovery::apply(app, session, &mut config, term, stop, input)?;
            recovery::discard_input()?;
        }
        if app.stage != Stage::Exit {
            term.draw(|f| app.draw(f))?;
        }
    }
    Ok(())
}

mod input;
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
use ratatui::{DefaultTerminal, Frame};
use rustix::termios::{QueueSelector, tcflush};
use std::{
    io,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tui_input::Input;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Check,
    Tools,
    Models(usize),
    Settings,
    Plan,
    Install,
    Done,
    Exit,
}

struct App {
    page: Page,
    form: Form,
    index: usize,
    editor: Option<Input>,
    groups: Vec<Group>,
    current: usize,
    undo: Option<bool>,
    note: &'static str,
    ready: bool,
    error: String,
    finish: Vec<String>,
    hits: Vec<(ratatui::layout::Rect, usize)>,
}

impl App {
    fn new(form: Form, first: bool, actions: &[Action]) -> Self {
        Self {
            page: if first { Page::Check } else { Page::Plan },
            form,
            index: 0,
            editor: None,
            groups: plan::groups(actions),
            current: 0,
            undo: None,
            note: "",
            ready: false,
            error: String::new(),
            finish: vec![],
            hits: vec![],
        }
    }
    fn visit(&mut self, page: Page) {
        self.page = page;
        self.index = 0;
        self.hits.clear();
        self.error.clear();
    }
}

pub(crate) fn run(session: &mut Session) -> Result<ExitCode, Error> {
    let first = session.facts.manifest.is_none();
    let form = Form::new(&session.config, detect(&session.facts), first)?;
    let mut app = App::new(form, first, &crate::domain::setup::plan(&session.facts));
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
            drop(term);
            drop(screen);
            if !app.finish.is_empty() && app.undo != Some(true) {
                crate::external::setup::radar_choice(&session.facts, true)?;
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
) -> Result<(), Error> {
    let parent = rustix::process::getppid();
    execute!(io::stdout(), terminal::BeginSynchronizedUpdate)?;
    term.draw(|f| app.draw(f))?;
    tcflush(io::stdin(), QueueSelector::IFlush).map_err(io::Error::from)?;
    execute!(io::stdout(), terminal::EndSynchronizedUpdate)?;
    app.ready = true;
    let mut config = session.config.clone();
    while app.page != Page::Exit {
        if stop.load(Ordering::Relaxed)
            || parent != rustix::process::getppid()
            || !window::connected()
        {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        let previous = app.page;
        app.event(&event::read()?);
        if app.page == Page::Plan && previous != Page::Plan {
            preview(app, session, &mut config, previous);
        }
        if app.page == Page::Install {
            recovery::apply(app, session, &mut config, term, stop)?;
        }
        if app.page != Page::Exit {
            term.draw(|f| app.draw(f))?;
        }
    }
    Ok(())
}

fn preview(app: &mut App, session: &mut Session, config: &mut String, previous: Page) {
    match app
        .form
        .render()
        .and_then(|text| Ok((session.preview(&text)?, text)))
    {
        Ok((actions, text)) => {
            app.groups = plan::groups(&actions);
            *config = text;
        }
        Err(error) => {
            app.visit(previous);
            app.error = error.to_string();
        }
    }
}

fn install(
    app: &mut App,
    session: &Session,
    config: &str,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
) -> Result<(), Error> {
    term.draw(|f| app.draw(f))?;
    let mut notes = vec![];
    session.apply(config, |index, _, event| {
        if let crate::external::setup::ApplyEvent::Notice(s) = event {
            notes.push(s.to_owned());
        }
        if !matches!(event, crate::external::setup::ApplyEvent::Start) {
            return Ok(());
        }
        if stop.load(Ordering::Relaxed) {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        app.current = index;
        term.draw(|f| app.draw(f))?;
        Ok(())
    })?;
    app.current = app.groups.iter().map(|g| g.rows.len()).sum();
    term.draw(|f| app.draw(f))?;
    let facts = &session.facts;
    app.finish = rows::finish(
        facts.settings.herdr && !facts.links_only,
        facts.integration.font.is_some(),
        crate::external::setup::hints(facts),
    );
    app.finish.extend(notes);
    app.finish
        .extend(crate::external::setup::chrome::guide(facts));
    app.visit(Page::Done);
    Ok(())
}

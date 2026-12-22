use super::{App, AtomicBool, DefaultTerminal, Error, Form, Session, Stage, detect, install};
use crossterm::event;
use rustix::termios::{QueueSelector, tcflush};
use std::{io, time::Duration};

pub(super) fn discard_input() -> io::Result<()> {
    tcflush(io::stdin(), QueueSelector::IFlush).map_err(io::Error::from)?;
    // Crossterm also buffers events from its terminal reads.
    while event::poll(Duration::from_millis(5))? {
        event::read()?;
    }
    Ok(())
}

pub(super) fn apply(
    app: &mut App,
    session: &mut Session,
    config: &mut String,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
) -> Result<(), Error> {
    if app.undo == Some(true) {
        let result = crate::external::setup::undo()?;
        app.finish = vec![result.into()];
        app.visit(Stage::Done);
        return Ok(());
    }
    let result = if app.error.is_empty() {
        install(app, session, config, term, stop)
    } else {
        reload(app, session, config)
    };
    match result {
        Err(Error::Io(e))
            if e.kind() == std::io::ErrorKind::Interrupted || e.raw_os_error() == Some(5) =>
        {
            Err(Error::Io(e))
        }
        Err(e) => {
            app.visit(Stage::Plan);
            app.error = e.to_string();
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

fn reload(app: &mut App, session: &mut Session, config: &mut String) -> Result<(), Error> {
    let adapter = if session.facts.settings.herdr {
        "herdr"
    } else {
        "none"
    };
    let fresh = Session::open(session.facts.links_only, Some(adapter.into()))?;
    let first = fresh.facts.manifest.is_none();
    let form = Form::new(&fresh.config, detect(&fresh.facts), first)?;
    *app = App::new(
        form,
        first,
        &crate::domain::setup::plan(&fresh.facts),
        super::plan::linked(&fresh.facts),
    );
    app.configure(&fresh);
    app.ready = true;
    config.clone_from(&fresh.config);
    *session = fresh;
    Ok(())
}

impl App {
    pub(super) fn configure(&mut self, session: &Session) {
        let layout = &session.facts.layout;
        self.note = crate::external::setup::session_note(layout);
        self.undo = layout
            .orch
            .join("setup/journal/complete")
            .is_file()
            .then_some(false);
    }
}

pub(super) fn preview(app: &mut App, session: &mut Session, config: &mut String) {
    match app
        .form
        .render()
        .and_then(|text| Ok((session.preview(&text)?, text)))
    {
        Ok((actions, text)) => {
            app.groups = super::plan::groups(&actions);
            app.summary = super::plan::summary(&actions, super::plan::linked(&session.facts));
            app.refusals = super::plan::refusals(&actions);
            *config = text;
        }
        Err(error) => {
            app.visit(Stage::Pick);
            app.error = error.to_string();
        }
    }
}

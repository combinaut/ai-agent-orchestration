use super::{App, AtomicBool, DefaultTerminal, Error, Form, Session, Stage, detect};
use crossterm::event;
use rustix::termios::{QueueSelector, tcflush};
use std::{io, sync::atomic::Ordering, time::Duration};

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
    input: &mut super::window::Input,
) -> Result<(), Error> {
    let result = if app.error.is_empty() {
        install(app, session, config, term, stop, input)
    } else {
        reload(app, session, config)
    };
    match result {
        Err(Error::Io(e)) if app.stage == Stage::Exit && e.kind() == io::ErrorKind::Interrupted => {
            Ok(())
        }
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
    let install_attempt = app.install_attempt;
    *app = App::new(
        form,
        &crate::domain::setup::plan(&fresh.facts),
        super::plan::linked(&fresh.facts),
    );
    app.install_attempt = install_attempt;
    app.configure(&fresh);
    app.ready = true;
    config.clone_from(&fresh.config);
    *session = fresh;
    Ok(())
}

impl App {
    pub(super) fn configure(&mut self, session: &Session) {
        let layout = &session.facts.layout;
        self.notes = vec![crate::external::setup::session_note(layout)];
        if session.facts.units.home_mismatch() {
            self.notes.push(crate::domain::setup::WATCHER_HOME_NOTICE);
        }
        self.backup = (crate::external::setup::relocating(&session.facts))
            .then(|| format!("Backup: {}", session.backup.display()));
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
            app.visit(Stage::Ask(0));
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
    input: &mut super::window::Input,
) -> Result<(), Error> {
    term.draw(|f| app.draw(f))?;
    let mut notes = vec![];
    let result = session.apply(config, |index, _, event| {
        if let crate::external::setup::ApplyEvent::Notice(s) = event {
            notes.push(s.to_owned());
        }
        app.current = index;
        checkpoint(app, term, stop, input)
    });
    let service_errors = match result {
        Ok(()) => None,
        Err(Error::Services(text)) => Some(text),
        Err(error) => return Err(error),
    };
    app.install_attempt = super::InstallAttempt::Applied;
    discard_input()?;
    super::verify::finish(
        app,
        &session.facts,
        notes,
        service_errors,
        term,
        stop,
        input,
    )
}

fn checkpoint(
    app: &mut App,
    term: &mut DefaultTerminal,
    stop: &AtomicBool,
    input: &mut super::window::Input,
) -> Result<(), Error> {
    term.draw(|f| app.draw(f))?;
    while let Some(event) = input.next_for(Duration::from_millis(1))? {
        app.event(&event);
        if app.stage == Stage::Exit {
            break;
        }
    }
    if stop.load(Ordering::Relaxed) || app.stage == Stage::Exit {
        return Err(io::Error::from(io::ErrorKind::Interrupted).into());
    }
    Ok(())
}

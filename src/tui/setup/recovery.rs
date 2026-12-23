use super::{App, AtomicBool, DefaultTerminal, Error, Form, Session, Stage, detect, rows};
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
) -> Result<(), Error> {
    let result = if app.error.is_empty() {
        install(app, session, config, term, stop)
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
) -> Result<(), Error> {
    term.draw(|f| app.draw(f))?;
    let mut notes = vec![];
    let result = session.apply(config, |index, _, event| {
        if let crate::external::setup::ApplyEvent::Notice(s) = event {
            notes.push(s.to_owned());
        }
        app.current = index;
        checkpoint(app, term, stop)
    });
    let service_errors = match result {
        Ok(()) => None,
        Err(Error::Services(text)) => Some(text),
        Err(error) => return Err(error),
    };
    app.current = app.groups.iter().map(|g| g.rows.len()).sum();
    term.draw(|f| app.draw(f))?;
    finish_done(app, &session.facts, notes);
    if let Some(text) = service_errors {
        app.finish[0] = "Setup finished with watcher service errors".into();
        app.finish.insert(
            2,
            "Set watchers.service = false to run without services.".into(),
        );
        app.finish.extend(text.lines().map(str::to_owned));
    }
    Ok(())
}

fn checkpoint(app: &mut App, term: &mut DefaultTerminal, stop: &AtomicBool) -> Result<(), Error> {
    loop {
        if stop.load(Ordering::Relaxed) || app.stage == Stage::Exit {
            return Err(io::Error::from(io::ErrorKind::Interrupted).into());
        }
        term.draw(|f| app.draw(f))?;
        let wait = if app.confirm == super::Confirmation::Stop {
            100
        } else {
            0
        };
        if event::poll(Duration::from_millis(wait))? {
            app.event(&event::read()?);
        } else if app.confirm != super::Confirmation::Stop {
            return Ok(());
        }
    }
}

fn finish_done(app: &mut App, facts: &crate::domain::setup::Facts, notes: Vec<String>) {
    let checks = crate::external::doctor::verify_done(
        facts.settings.herdr && !facts.links_only,
        &app.form.enabled,
    );
    let gh_ok = checks.iter().any(|c| {
        c.state != crate::external::doctor::DoneState::Pending && c.label.contains("GitHub")
    });
    app.logins = rows::missing_logins(&app.form, crate::external::setup::start::signed_in, gh_ok);
    app.finish = rows::done_rows(&checks, &app.logins, facts.integration.font.is_some());
    app.finish.splice(1..1, app.backup.clone());
    if super::startup::gemini_enabled(&app.form)
        && !crate::external::agents::gemini::onboarding_complete(&facts.layout.home)
    {
        app.finish
            .push("Enter also opens Antigravity's first-run terms and privacy choices.".into());
        app.logins.retain(|step| step.program != "agy");
    }
    app.finish.extend(notes);
    app.finish
        .extend(crate::external::setup::chrome::guide(facts));
    app.visit(Stage::Done);
}

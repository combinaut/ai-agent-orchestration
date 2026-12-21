use super::{App, AtomicBool, DefaultTerminal, Error, Form, Page, Session, detect, install};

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
        Err(Error::Io(e))
            if e.kind() == std::io::ErrorKind::Interrupted || e.raw_os_error() == Some(5) =>
        {
            Err(Error::Io(e))
        }
        Err(e) => {
            app.visit(Page::Plan);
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
    *app = App::new(form, first, &crate::domain::setup::plan(&fresh.facts));
    app.ready = true;
    config.clone_from(&fresh.config);
    *session = fresh;
    Ok(())
}

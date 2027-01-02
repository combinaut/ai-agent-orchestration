use super::{DeviceName, Folder, Instant, Request, Ui, Window, io};
use crossterm::event::KeyCode as Key;
pub(in crate::external::remote::guide) struct Pair {
    pub(in crate::external::remote::guide) name: DeviceName,
    pub(in crate::external::remote::guide) code: String,
    pub(in crate::external::remote::guide) start: Instant,
}

pub(in crate::external::remote::guide) fn issue(
    ui: &mut Ui,
    app: &mut Window<'_>,
    folder: &Folder,
    login: &str,
    previous: Option<&DeviceName>,
) -> io::Result<Option<Pair>> {
    let mut previous = previous;
    loop {
        let Some(name) = name(ui, login, previous.take())? else {
            return Ok(None);
        };
        match first_code(ui, app, folder, name) {
            Ok(pair) => return Ok(pair),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
            Err(e) => ui.retry(&e.to_string())?,
        }
    }
}

fn first_code(
    ui: &mut Ui,
    app: &mut Window<'_>,
    folder: &Folder,
    name: DeviceName,
) -> io::Result<Option<Pair>> {
    loop {
        match start(app, folder, name.clone()) {
            Err(e) if e.kind() == io::ErrorKind::ConnectionAborted => (),
            result => return result.map(Some),
        }
        if !retry_pairing(ui)? {
            return Ok(None);
        }
    }
}

pub(in crate::external::remote::guide) fn make(
    app: &Window<'_>,
    name: DeviceName,
) -> io::Result<(Pair, u64)> {
    let view = app.ask(Request::Issue(name.as_str().into()))?;
    let code = view
        .code
        .ok_or_else(|| io::Error::other("No pairing code"))?;
    Ok((
        Pair {
            name,
            code,
            start: Instant::now(),
        },
        view.remaining,
    ))
}

pub(in crate::external::remote::guide) fn name(
    ui: &mut Ui,
    login: &str,
    previous: Option<&DeviceName>,
) -> io::Result<Option<DeviceName>> {
    let mut initial = previous.map_or("My device", DeviceName::as_str).to_owned();
    let mut edit = previous.is_none();
    loop {
        let Some(value) = prompt(ui, &initial, edit)? else {
            return Ok(None);
        };
        initial = value;
        let name = match initial.parse::<DeviceName>() {
            Ok(name) => name,
            Err(e) => {
                ui.retry(&e.to_string())?;
                continue;
            }
        };
        match super::super::setup::phone(ui, login)? {
            Key::Enter => return Ok(Some(name)),
            Key::Tab => edit = true,
            _ => return Ok(None),
        }
    }
}

fn prompt(ui: &mut Ui, initial: &str, edit: bool) -> io::Result<Option<String>> {
    if !edit {
        return Ok(Some(initial.to_owned()));
    }
    let hint = "Choose a name you’ll recognize in the Safety list.";
    ui.entry("1 of 3 · Name of your device", hint, initial, true)
}

pub(in crate::external::remote::guide) fn start(
    app: &mut Window<'_>,
    folder: &Folder,
    name: DeviceName,
) -> io::Result<Pair> {
    if matches!(app, Window::Attached(_)) && app.ask(Request::View).is_err() {
        *app = Window::attach(folder)
            .map_err(|e| io::Error::new(io::ErrorKind::ConnectionAborted, e))?;
    }
    make(app, name).map(|(pair, _)| pair)
}

pub(in crate::external::remote::guide) fn retry_pairing(ui: &mut Ui) -> io::Result<bool> {
    loop {
        ui.draw(
            "3 of 3 · Pair your device",
            "The connection paused. Press Enter to get your code.",
            "Esc cancel",
        )?;
        match ui.read_key()? {
            Some(Key::Enter) => return Ok(true),
            Some(Key::Esc) => return Ok(false),
            Some(Key::Char('q')) => return Err(io::ErrorKind::Interrupted.into()),
            _ => {}
        }
    }
}

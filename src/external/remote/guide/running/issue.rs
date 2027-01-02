use super::{DeviceName, Instant, Request, Ui, Window, io};
use crossterm::event::KeyCode as Key;
pub(in crate::external::remote::guide) struct Pair {
    pub(in crate::external::remote::guide) name: DeviceName,
    pub(in crate::external::remote::guide) code: String,
    pub(in crate::external::remote::guide) start: Instant,
}

pub(in crate::external::remote::guide) fn issue(
    ui: &mut Ui,
    app: &Window<'_>,
    login: &str,
    previous: Option<&DeviceName>,
) -> io::Result<Option<Pair>> {
    let mut previous = previous;
    loop {
        let Some(name) = name(ui, login, previous.take())? else {
            return Ok(None);
        };
        match make(app, name) {
            Ok((pair, _)) => return Ok(Some(pair)),
            Err(e) => ui.retry(&e.to_string())?,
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

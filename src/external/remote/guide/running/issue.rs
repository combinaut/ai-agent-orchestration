use super::{DeviceName, Instant, Request, Ui, Window, io};
pub(in crate::external::remote::guide) struct Pair {
    pub(in crate::external::remote::guide) name: DeviceName,
    pub(in crate::external::remote::guide) code: String,
    pub(in crate::external::remote::guide) start: Instant,
}

pub(in crate::external::remote::guide) fn issue(
    ui: &mut Ui,
    app: &Window<'_>,
    back: bool,
) -> io::Result<Option<Pair>> {
    let mut initial = "My device".to_owned();
    loop {
        let Some(name) = name(ui, &initial, back)? else {
            return Ok(None);
        };
        name.as_str().clone_into(&mut initial);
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
    initial: &str,
    back: bool,
) -> io::Result<Option<DeviceName>> {
    let mut initial = initial.to_owned();
    loop {
        let hint = "This name appears in the Safety list.";
        let Some(value) = ui.entry("Name of your device", hint, &initial, back)? else {
            return Ok(None);
        };
        initial = value;
        match initial.parse::<DeviceName>() {
            Ok(name) => return Ok(Some(name)),
            Err(e) => ui.retry(&e.to_string())?,
        }
    }
}

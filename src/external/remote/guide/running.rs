use super::{
    Folder,
    control::{Request, View, Window},
};
use crate::{
    domain::remote::DeviceName,
    tui::remote::{Problem, Ui, pair},
};
use std::{
    io,
    time::{Duration, Instant},
};

struct Pair {
    name: DeviceName,
    code: String,
    start: Instant,
}

fn issue(ui: &mut Ui, app: &Window<'_>, back: bool) -> io::Result<Option<Pair>> {
    let mut initial = "iPhone".to_owned();
    loop {
        let hint = "This name appears in the Safety list.";
        let Some(value) = ui.entry("Name of your phone", hint, &initial, back)? else {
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
        match make(app, name) {
            Ok(pair) => return Ok(Some(pair)),
            Err(e) => ui.retry(&e.to_string())?,
        }
    }
}

fn make(app: &Window<'_>, name: DeviceName) -> io::Result<Pair> {
    let code = app
        .ask(Request::Issue(name.as_str().into()))?
        .code
        .ok_or_else(|| io::Error::other("No pairing code"))?;
    Ok(Pair {
        name,
        code,
        start: Instant::now(),
    })
}

fn mark(done: bool) -> char {
    if done { '✔' } else { '○' }
}

fn pairing(ui: &mut Ui, app: &View, attached: bool, current: &Pair, back: bool) -> io::Result<()> {
    let (w, h) = ui.qr_size()?;
    let p = app.progress;
    let seconds = app.remaining;
    let body = if p.passkey() {
        "Passkey saved. Sign in on your phone.".into()
    } else if seconds == 0 {
        Problem::Expired.text()
    } else {
        let url = format!("{}/pair", app.origin);
        let prompt = pair(&url, &current.code, w, h);
        format!(
            "{prompt}\nValid for {}:{:02}. Works once.",
            seconds / 60,
            seconds % 60
        )
    };
    let status = format!(
        "{} Page opened  {} Passkey  {} Signed in",
        mark(p.page),
        mark(p.passkey()),
        mark(p.signed())
    );
    let hint = hint(app, current, p);
    let body = format!("{body}\n{status}\n{hint}");
    ui.draw(
        "Pair your phone",
        &body,
        &format!(
            "{}{}q {}   Esc quit",
            if p.passkey() { "" } else { "n new code   " },
            if back { "b back   " } else { "" },
            if attached { "close" } else { "switch off" }
        ),
    )
}

fn running(
    ui: &mut Ui,
    app: &View,
    attached: bool,
    folder: &Folder,
    count: usize,
    paired: Option<&DeviceName>,
) -> io::Result<()> {
    let path = folder.path("log.db");
    let percent = app
        .percent
        .ok_or_else(|| io::Error::other(Problem::Log(&path.to_string_lossy()).text()))?;
    let line = paired.map_or_else(
        || "Open this address on your phone.".into(),
        |name| format!("✔ {} paired and signed in", name.as_str()),
    );
    let url = &app.origin;
    let (note, keys) = if attached {
        (
            "You can close this window. Run orch remote off to stop.",
            "a add a device   q close",
        )
    } else {
        (
            "Keep this window open or press k to keep sharing after login.",
            "a add a device   k keep on in background   q switch off",
        )
    };
    let body = format!(
        "✔ {url}\n{line}\n{count} of 8 devices · log {percent}% full\n\n{note}\nLost a phone? Find its name with orch remote devices.\nReplace NAME in orch remote lock-out \"NAME\"."
    );
    ui.draw("Remote is on", &body, keys)
}

pub(super) fn run(ui: &mut Ui, app: &Window<'_>, folder: &Folder) -> io::Result<bool> {
    let attached = matches!(app, Window::Attached(_));
    let mut current: Option<Pair> = None;
    let mut paired = None;
    loop {
        let view = app.ask(Request::View)?;
        if current.is_some() && view.progress.signed() {
            paired = current.take().map(|p| p.name);
        }
        let devices = super::super::devices(folder.path("")).map_err(io::Error::other)?;
        let count = devices.len();
        paired = still_paired(paired, devices.iter().map(|d| &d.name));
        if count == 0 && current.is_none() {
            current = issue(ui, app, false)?;
            continue;
        }
        if let Some(active) = &current {
            pairing(ui, &view, attached, active, count > 0)?;
        } else {
            running(ui, &view, attached, folder, count, paired.as_ref())?;
        }
        let key = ui.wait(Instant::now() + Duration::from_millis(500))?;
        if key == Some('k') && !attached && current.is_none() {
            return Ok(true);
        }
        action(ui, app, count, &mut current, key)?;
    }
}

fn action(
    ui: &mut Ui,
    app: &Window<'_>,
    count: usize,
    current: &mut Option<Pair>,
    key: Option<char>,
) -> io::Result<()> {
    match (key, current.as_ref()) {
        (Some('a'), None) if count < 8 => *current = issue(ui, app, true)?,
        (Some('b'), Some(_)) if count > 0 => {
            app.ask(Request::Cancel)?;
            *current = None;
        }
        (Some('a'), None) => {
            ui.retry("8 devices are paired. Use orch remote lock-out to remove one.")?;
        }
        (Some('n'), Some(active)) if !app.ask(Request::View)?.progress.passkey() => {
            match make(app, active.name.clone()) {
                Ok(pair) => *current = Some(pair),
                Err(e) => ui.retry(&e.to_string())?,
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn still_paired<'a>(
    paired: Option<DeviceName>,
    mut names: impl Iterator<Item = &'a DeviceName>,
) -> Option<DeviceName> {
    paired.filter(|phone| names.any(|name| phone.same(name)))
}

fn hint(app: &View, current: &Pair, p: super::http::Progress) -> String {
    if p.wrong {
        Problem::Login(&app.login).text()
    } else if !p.page && current.start.elapsed() >= Duration::from_secs(30) {
        Problem::Phone.text()
    } else {
        String::new()
    }
}

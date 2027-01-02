use super::{
    Folder,
    control::{Request, View, Window},
};
use crate::{
    domain::remote::DeviceName,
    tui::remote::{Problem, Ui, pair},
};
use crossterm::event::KeyCode as Key;
use std::{
    io,
    time::{Duration, Instant},
};

mod issue;
pub(super) use issue::{Pair, issue, make, name, retry_pairing, start};

fn mark(done: bool) -> char {
    if done { '✔' } else { '○' }
}

fn pairing(ui: &mut Ui, app: &View, attached: bool, current: &Pair) -> io::Result<()> {
    let p = app.progress;
    let status = format!(
        "{} Page opened  {} Passkey  {} Signed in",
        mark(p.page),
        mark(p.passkey()),
        mark(p.signed())
    );
    let hint = hint(app, current, p);
    ui.draw_scan(
        "3 of 3 · Pair your device",
        &format!(
            "{}b back   q {}   Esc cancel",
            if p.passkey() { "" } else { "n new code   " },
            if attached { "close" } else { "switch off" }
        ),
        |w, h| {
            let body = prompt(app, current, w, h);
            format!("{body}\n{status}\n{hint}")
        },
    )
}

fn prompt(app: &View, current: &Pair, w: u16, h: u16) -> String {
    let p = app.progress;
    let seconds = app.remaining;
    if p.passkey() {
        crate::tui::remote::saved()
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
    }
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
        || "Open this address on your device.".into(),
        |name| {
            format!(
                "✔ {} paired and signed in\n{}",
                name.as_str(),
                crate::tui::remote::HOME_SCREEN
            )
        },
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
            "a add a device   k keep on in background   q or Esc switch off   Ctrl-C stop immediately",
        )
    };
    let body = format!(
        "✔ {url}\n{line}\n{count} of 8 devices · log {percent}% full\n\n{note}\nLost a device? Find its name with orch remote devices.\nReplace NAME in orch remote lock-out \"NAME\"."
    );
    ui.draw("Remote is on", &body, keys)
}

pub(super) fn run(ui: &mut Ui, app: &mut Window<'_>, folder: &Folder) -> io::Result<bool> {
    let attached = matches!(app, Window::Attached(_));
    ui.foreground = !attached;
    let mut current: Option<Pair> = None;
    let mut paired = None;
    let mut first = true;
    loop {
        let view = read_view(app, folder, current.is_some())?;
        if current.is_some() && view.progress.signed() {
            paired = current.take().map(|p| p.name);
        }
        let devices = super::super::devices(folder.path("")).map_err(io::Error::other)?;
        let count = devices.len();
        paired = still_paired(paired, devices.iter().map(|d| &d.name));
        if std::mem::take(&mut first) && count == 0 {
            current = issue(ui, app, folder, &view.login, None)?;
            continue;
        }
        if let Some(active) = &current {
            pairing(ui, &view, attached, active)?;
        } else {
            running(ui, &view, attached, folder, count, paired.as_ref())?;
        }
        let key = ui.wait_key(Instant::now() + Duration::from_millis(500))?;
        if key == Some(Key::Char('k')) && !attached && current.is_none() {
            return Ok(true);
        }
        action(ui, app, folder, &view, count, &mut current, key)?;
    }
}

fn read_view(app: &mut Window<'_>, folder: &Folder, pairing: bool) -> io::Result<View> {
    match app.ask(Request::View) {
        Err(_) if !pairing && matches!(app, Window::Attached(_)) => {
            *app = Window::attach(folder)?;
            app.ask(Request::View)
        }
        result => result,
    }
}

fn action(
    ui: &mut Ui,
    app: &mut Window<'_>,
    folder: &Folder,
    view: &View,
    count: usize,
    current: &mut Option<Pair>,
    key: Option<Key>,
) -> io::Result<()> {
    match (key, current.as_ref()) {
        (Some(Key::Char('a')), None) if count < 8 => {
            *current = issue(ui, app, folder, &view.login, None)?;
        }
        (Some(key @ (Key::Char('b') | Key::Esc)), Some(active)) => {
            app.ask(Request::Cancel)?;
            *current = if key == Key::Char('b') {
                issue(ui, app, folder, &view.login, Some(&active.name))?
            } else {
                None
            };
        }
        (Some(Key::Char('a')), None) => {
            ui.retry("8 devices are paired. Use orch remote lock-out to remove one.")?;
        }
        (Some(Key::Char('n')), Some(active)) if !app.ask(Request::View)?.progress.passkey() => {
            match make(app, active.name.clone()) {
                Ok((pair, _)) => *current = Some(pair),
                Err(e) => ui.retry(&e.to_string())?,
            }
        }
        (Some(Key::Esc), None) => ui.stop_sharing()?,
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

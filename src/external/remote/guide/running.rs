use crate::external::remote::{clock, devices::Error, folder::Folder, http::App};
use crate::{
    domain::remote::{Code, DeviceName},
    tui::remote::{Problem, Ui, pair},
};
use std::{
    io,
    time::{Duration, Instant},
};

struct Pair {
    name: DeviceName,
    code: Code,
    start: Instant,
}

fn issue(ui: &mut Ui, app: &App, initial: &str) -> io::Result<Pair> {
    let mut initial = initial.to_owned();
    loop {
        initial = ui.input("Name of this device", &initial)?;
        let name = match initial.parse::<DeviceName>() {
            Ok(name) => name,
            Err(e) => {
                ui.retry(&e.to_string())?;
                continue;
            }
        };
        match make(app, name) {
            Ok(pair) => return Ok(pair),
            Err(Error::Duplicate) => ui.retry("That name is in use. Pick another name.")?,
            Err(e) => return Err(io::Error::other(e)),
        }
    }
}

fn make(app: &App, name: DeviceName) -> Result<Pair, Error> {
    let code = app.auth.issue(name.clone(), clock::now())?;
    app.clear_progress();
    Ok(Pair {
        name,
        code,
        start: Instant::now(),
    })
}

fn renew(ui: &mut Ui, app: &App, active: &Pair) -> io::Result<Pair> {
    loop {
        match make(app, active.name.clone()) {
            Ok(pair) => return Ok(pair),
            Err(e) => ui.retry(&e.to_string())?,
        }
    }
}

fn mark(done: bool) -> char {
    if done { '✔' } else { '○' }
}

fn pairing(ui: &mut Ui, app: &App, current: &Pair) -> io::Result<()> {
    let (w, h) = ui.qr_size()?;
    let p = app.progress();
    let seconds = app.auth.remaining(clock::now());
    let body = if p.passkey() {
        "Passkey saved. Sign in on your phone.".into()
    } else if seconds == 0 {
        Problem::Expired.text()
    } else {
        let prompt = pair(&app.site.origin, &current.code.to_string(), w, h);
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
        if p.passkey() {
            "q switch off   Esc quit"
        } else {
            "n new code   q switch off   Esc quit"
        },
    )
}

fn running(
    ui: &mut Ui,
    app: &App,
    folder: &Folder,
    count: usize,
    paired: Option<&DeviceName>,
) -> io::Result<()> {
    let path = folder.path("log.db");
    let log = app
        .auth
        .glance()
        .ok_or_else(|| io::Error::other(Problem::Log(&path.to_string_lossy()).text()))?;
    let line = paired.map_or_else(
        || "Open this address on your phone.".into(),
        |name| format!("✔ {} paired and signed in", name.as_str()),
    );
    let url = &app.site.origin;
    let percent = log.percent;
    let body = format!(
        "✔ {url}\n{line}\n{count} of 8 devices · log {percent}% full\n\nYou can leave this window open. To come back later, run orch remote again.\nLost a phone? orch remote lock-out iPhone"
    );
    ui.draw("Remote is on", &body, "a add a device   q switch off")
}

pub(super) fn run(ui: &mut Ui, app: &App, folder: &Folder) -> io::Result<()> {
    let mut current: Option<Pair> = None;
    let mut paired = None;
    loop {
        let devices = app.auth.devices().map_err(|_| {
            io::Error::other(
                Problem::Damaged(&folder.path("devices.json").to_string_lossy()).text(),
            )
        })?;
        if current.is_some() && app.progress().signed() {
            paired = current.take().map(|p| p.name);
        }
        if devices.is_empty() && current.is_none() {
            current = Some(issue(ui, app, "iPhone")?);
        }
        if let Some(active) = &current {
            pairing(ui, app, active)?;
        } else {
            running(ui, app, folder, devices.len(), paired.as_ref())?;
        }
        let key = ui.wait(Instant::now() + Duration::from_millis(500))?;
        match (key, &current) {
            (Some('a'), None) if devices.len() < 8 => current = Some(issue(ui, app, "iPhone")?),
            (Some('a'), None) => {
                ui.retry("8 devices are paired. Use orch remote lock-out to remove one.")?;
            }
            (Some('n'), Some(active)) if !app.progress().passkey() => {
                current = Some(renew(ui, app, active)?);
            }
            _ => {}
        }
    }
}

fn hint(app: &App, current: &Pair, p: super::http::Progress) -> String {
    if p.wrong {
        Problem::Login(app.site.login.as_deref().unwrap_or_default()).text()
    } else if !p.page && current.start.elapsed() >= Duration::from_secs(30) {
        Problem::Phone.text()
    } else {
        String::new()
    }
}

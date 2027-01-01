use super::{App, Error, Folder, clock};
use crate::external::remote::devices::Listed;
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

fn issue(ui: &mut Ui, app: &App, back: bool) -> io::Result<Option<Pair>> {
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
            Err(Error::Duplicate) => ui.retry("That name is in use. Pick another name.")?,
            Err(e) => ui.retry(&e.to_string())?,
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

fn mark(done: bool) -> char {
    if done { '✔' } else { '○' }
}

fn pairing(ui: &mut Ui, app: &App, current: &Pair, back: bool) -> io::Result<()> {
    let (w, h) = ui.qr_size()?;
    let p = app.progress();
    let seconds = app.auth.remaining(clock::now());
    let body = if p.passkey() {
        "Passkey saved. Sign in on your phone.".into()
    } else if seconds == 0 {
        Problem::Expired.text()
    } else {
        let url = format!("{}/pair", app.site.origin);
        let prompt = pair(&url, &current.code.to_string(), w, h);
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
            "{}{}q switch off   Esc quit",
            if p.passkey() { "" } else { "n new code   " },
            if back { "b back   " } else { "" }
        ),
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
        "✔ {url}\n{line}\n{count} of 8 devices · log {percent}% full\n\nKeep this window open. To come back later, run orch remote again.\nLost a phone? Find its name with orch remote devices.\nReplace NAME in orch remote lock-out \"NAME\"."
    );
    ui.draw("Remote is on", &body, "a add a device   q switch off")
}

pub(super) fn run(ui: &mut Ui, app: &App, folder: &Folder) -> io::Result<()> {
    let mut current: Option<Pair> = None;
    let mut paired = None;
    loop {
        if current.is_some() && app.progress().signed() {
            paired = current.take().map(|p| p.name);
        }
        let devices = devices(app, folder)?;
        let count = devices.len();
        paired = still_paired(paired, devices.iter().map(|d| &d.name));
        if count == 0 && current.is_none() {
            current = issue(ui, app, false)?;
        }
        if let Some(active) = &current {
            pairing(ui, app, active, count > 0)?;
        } else {
            running(ui, app, folder, count, paired.as_ref())?;
        }
        let key = ui.wait(Instant::now() + Duration::from_millis(500))?;
        action(ui, app, count, &mut current, key)?;
    }
}

fn action(
    ui: &mut Ui,
    app: &App,
    count: usize,
    current: &mut Option<Pair>,
    key: Option<char>,
) -> io::Result<()> {
    match (key, current.as_ref()) {
        (Some('a'), None) if count < 8 => *current = issue(ui, app, true)?,
        (Some('b'), Some(_)) if count > 0 => {
            app.auth
                .cancel_pairing()
                .map_err(|_| io::Error::other("Cannot close pairing. Run orch remote off."))?;
            *current = None;
        }
        (Some('a'), None) => {
            ui.retry("8 devices are paired. Use orch remote lock-out to remove one.")?;
        }
        (Some('n'), Some(active)) if !app.progress().passkey() => {
            match make(app, active.name.clone()) {
                Ok(pair) => *current = Some(pair),
                Err(e) => ui.retry(&e.to_string())?,
            }
        }
        _ => {}
    }
    Ok(())
}

fn still_paired<'a>(
    paired: Option<DeviceName>,
    mut names: impl Iterator<Item = &'a DeviceName>,
) -> Option<DeviceName> {
    paired.filter(|phone| names.any(|name| phone.same(name)))
}

#[test]
fn locking_out_the_last_paired_phone_clears_its_confirmation() {
    let first = "Phone 1".parse().unwrap();
    let last: DeviceName = "Phone 2".parse().unwrap();
    let paired = still_paired(Some(last.clone()), [&first, &last].into_iter());
    assert!(paired.is_some());
    let paired = still_paired(paired, std::iter::once(&first));
    assert!(paired.is_none());
}

fn devices(app: &App, folder: &Folder) -> io::Result<Vec<Listed>> {
    app.auth.devices().map_err(|_| {
        io::Error::other(Problem::Damaged(&folder.path("devices.json").to_string_lossy()).text())
    })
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

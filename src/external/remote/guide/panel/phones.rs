use super::{Folder, Page, Status, View, background, io, remote, status};
use crate::{
    external::remote::{
        clock,
        devices::{DeviceFile, Listed},
        log::{Glance, Log, MAX_PAGES},
    },
    tui::remote::panel::{Mode, Phone},
};

fn advice(result: io::Result<Status>) -> &'static str {
    match result {
        Ok(Status::Ready(_)) => "",
        Ok(Status::Login) => "Sign in to Tailscale on this Mac.",
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            "Install Tailscale and turn on its CLI in Settings."
        }
        Err(_) => "Open Tailscale on this Mac and connect.",
    }
}

pub(super) fn saved(folder: &Folder, enabled: bool, running: bool) -> io::Result<Page> {
    let host = DeviceFile::of_any_host(folder.clone())
        .host()
        .map_err(io::Error::other)?;
    let mut page = Page {
        mode: match (enabled, running) {
            (true, _) => Mode::Unavailable,
            (false, true) => Mode::Foreground,
            (false, false) => Mode::Off,
        },
        ..Page::default()
    };
    if !host.is_empty() {
        page.address = format!("https://{host}");
    }
    page.note = match (enabled, running) {
        (true, true) => "Remote is not responding or is out of date. Press r to restart.".into(),
        (true, false) => "Remote is not responding. Press r to restart.\n".into(),
        (false, true) => "Remote is open in a window. Press k there to keep it on.\n".into(),
        (false, false) => advice(status()).into(),
    };
    page.phones = phones(folder, None, running || enabled)?;
    Ok(page)
}

pub(super) fn live(folder: &Folder, view: &View) -> io::Result<Page> {
    let warning = background::problem(folder)?;
    Ok(Page {
        mode: if warning.is_some() {
            Mode::Unavailable
        } else {
            Mode::Ready
        },
        note: warning.map_or_else(String::new, |problem| match advice(status()) {
            "" if problem == "Starting" => "Waiting for Tailscale…".into(),
            "" => problem,
            hint => hint.into(),
        }),
        address: view.origin.clone(),
        login: view.login.clone(),
        phones: phones(folder, Some(view), false)?,
        ..Page::default()
    })
}

fn phones(folder: &Folder, view: Option<&View>, unknown: bool) -> io::Result<Vec<Phone>> {
    let devices = remote::devices(folder.path("")).map_err(io::Error::other)?;
    let glance = if !devices.is_empty() && folder.identity("log.db")?.is_some() {
        Log::new(folder.clone(), MAX_PAGES).read().ok()
    } else {
        None
    };
    Ok(devices
        .into_iter()
        .map(|d| phone(d, view, unknown, glance.as_ref()))
        .collect())
}

fn phone(device: Listed, view: Option<&View>, unknown: bool, glance: Option<&Glance>) -> Phone {
    let idle = view.and_then(|v| {
        v.activity
            .iter()
            .filter(|(id, _)| *id == device.id)
            .map(|(_, ago)| *ago)
            .min()
    });
    let state = match (unknown, idle) {
        (true, _) => "status unknown",
        (_, Some(_)) => "signed in",
        (_, None) => "signed out",
    };
    let id = device.id.uuid().to_string();
    let event = glance.and_then(|g| g.entries.iter().find(|e| e.device.as_ref() == Some(&id)));
    let seen = idle
        .map(|ago| clock::utc(clock::since_1970().saturating_sub(ago)))
        .or_else(|| event.map(|e| e.time));
    let seen = seen.map_or_else(
        || "unknown".into(),
        |t| format!("{} {:02}:{:02} UTC", t.date(), t.hour(), t.minute()),
    );
    Phone {
        name: device.name,
        detail: format!("{state} · last seen {seen}"),
    }
}

#[test]
fn missing_tailscale() {
    let error = io::Error::from(io::ErrorKind::NotFound);
    assert!(advice(Err(error)).contains("Install Tailscale"));
}

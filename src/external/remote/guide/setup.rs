use crate::external::remote::{
    devices::{DeviceFile, Error},
    instance::Instance,
    tailscale::{
        Identity, Status,
        control::{command, status},
    },
};
use crate::{
    domain::remote::steps::{Facts, Mac, Name, Step, valid_name},
    tui::remote::{Problem, Ui},
};
use std::{
    io,
    time::{Duration, Instant},
};

mod waiting;
use waiting::{login, page, phone};
const POLL: Duration = Duration::from_secs(2);

fn name(host: &str, saved: &str) -> Name {
    if saved.is_empty() {
        Name::Ask
    } else if saved == host {
        Name::Accepted
    } else {
        Name::Changed
    }
}

fn check(saved: &str) -> io::Result<(Step, Option<Identity>)> {
    let mut facts = Facts::default();
    let id = match status() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
        Ok(Status::Login) => {
            facts.mac = Mac::Login;
            None
        }
        Ok(Status::Ready(id)) => {
            facts = Facts {
                mac: Mac::Ready,
                phone: id.phone,
                name: name(&id.host, saved),
                https: id.https,
            };
            Some(id)
        }
    };
    Ok((facts.next(), id))
}

pub(super) fn setup(
    ui: &mut Ui,
    file: &DeviceFile,
    instance: &Instance,
) -> Result<Identity, Error> {
    let mut previous = None;
    let mut renamed = None;
    loop {
        let saved = file.host()?;
        let host = saved.clone();
        let (step, id) = match super::panel::check(ui, move || check(&host))? {
            Ok(facts) => facts,
            Err(e) => {
                ui.retry(&e.to_string())?;
                continue;
            }
        };
        let again = previous == Some(step);
        previous = Some(step);
        match (step, id) {
            (Step::Route, Some(id)) => return Ok(id),
            (Step::Name, Some(id)) => {
                accept(ui, &id, &mut renamed, file, instance)?;
            }
            (Step::Forget, Some(id)) => {
                forget(ui)?;
                file.accept(instance, &id.host, Some(&saved))?;
            }
            (Step::Phone, Some(id)) => phone(ui, &id.login, again)?,
            (Step::Login, _) => login(ui, again)?,
            (Step::Install | Step::Https, _) => page(ui, step, again)?,
            _ => return Err(io::Error::other("Missing Tailscale details").into()),
        }
    }
}

fn forget(ui: &mut Ui) -> io::Result<()> {
    ui.confirm(
        "Name of this Mac",
        &Problem::Changed.text(),
        "Yes, remove the old pairings",
    )
}

fn accept(
    ui: &mut Ui,
    id: &Identity,
    renamed: &mut Option<String>,
    file: &DeviceFile,
    instance: &Instance,
) -> Result<(), Error> {
    if keep(ui, id, renamed)? {
        file.accept(instance, &id.host, None)?;
    }
    Ok(())
}

fn keep(ui: &mut Ui, id: &Identity, renamed: &mut Option<String>) -> io::Result<bool> {
    let host = id.host.split('.').next().unwrap_or_default();
    if renamed.as_deref() == Some(host) {
        ui.draw(
            "Name of this Mac",
            "Waiting for the new name…",
            "r pick again   Esc quit",
        )?;
        if ui.wait(Instant::now() + POLL)? != Some('r') {
            return Ok(false);
        }
    }
    let text = format!(
        "✔ Signed in as {}\n? Use the name {host}?\nThe name goes on a public list for good.\nThe app itself stays private.",
        id.login
    );
    if ui.choose("Name of this Mac", &text, "Keep it", "Pick another name")? {
        return Ok(true);
    }
    let next = ui.input("New name for this Mac", "")?;
    if !valid_name(&next) || next == host {
        ui.retry("Pick a different name with lowercase letters, numbers or hyphens.")?;
        return Ok(false);
    }
    ui.confirm(
        "Change this Mac’s address",
        &format!("Rename this Mac to {next}?"),
        "Yes, rename it",
    )?;
    super::panel::check(ui, move || command(&["set", &format!("--hostname={next}")]))??;
    *renamed = Some(host.to_owned());
    Ok(false)
}

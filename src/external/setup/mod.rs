use crate::domain::setup::{
    Checkout, Destination, Entry, Error, Facts, Herdr, Instructions, Integration, Inventory,
    Layout, System, Units, config::Settings, targets,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs, io,
    path::{Path, PathBuf},
};

mod apply;
mod relocate;
pub(crate) use relocate::session_note;
mod session;
pub(crate) use session::Event as ApplyEvent;
pub(crate) use session::{Session, undo};
mod checkout;
pub(crate) mod child;
mod detect;
mod files;
pub(crate) use detect::detect;
mod machine;
mod migration;
mod settings;

use checkout::{Source, checkout, git};
use settings::{layout, settings};

fn variable(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}

fn required_home() -> Result<PathBuf, Error> {
    variable("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| Error::Refused("HOME is unset".into()))
}

fn herdr_binary(home: &Path) -> PathBuf {
    which::which("herdr").unwrap_or_else(|_| home.join(".local/bin/herdr"))
}

fn read(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(|e| Error::Read(path.into(), e))
}

fn list(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    match fs::read_dir(dir) {
        Ok(items) => {
            let mut paths = items
                .map(|e| e.map(|x| x.path()))
                .collect::<Result<Vec<_>, _>>()?;
            paths.sort();
            Ok(paths)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(Error::Read(dir.into(), e)),
    }
}

#[derive(Default)]
struct Inputs {
    inventory: Inventory,
    integration: Integration,
    instructions: Instructions,
    units: Units,
    entries: BTreeMap<PathBuf, Entry>,
}

fn gather(
    layout: &Layout,
    settings: &mut Settings,
    source: &Source,
    manifest: Option<&BTreeSet<PathBuf>>,
    links_only: bool,
) -> Result<Inputs, Error> {
    machine::preflight()?;
    let inventory = files::inventory(source)?;
    let instructions = files::rules(layout, source, &inventory)?;
    let integration = integrations(layout, source, settings, links_only)?;
    let units = if links_only {
        Units::default()
    } else {
        machine::services(layout, source, settings, &inventory)?
    };
    let mut entries = files::links(layout, &inventory, manifest)?;
    entries.extend(files::rule_entries(layout)?);
    if !links_only {
        conversions::collect(layout, settings)?;
        entries.extend(files::personal_entries(
            layout,
            settings,
            &units,
            &integration,
        )?);
    }
    Ok(Inputs {
        inventory,
        integration,
        instructions,
        units,
        entries,
    })
}

pub(crate) fn inspect(
    source: Option<PathBuf>,
    links_only: bool,
    adapter: Option<String>,
) -> Result<Facts, Error> {
    inspect_locked(source, links_only, adapter, false)
}

fn inspect_checkout(layout: &Layout, blocked: bool) -> Result<Checkout, Error> {
    if blocked {
        return Ok(Checkout::default());
    }
    checkout(&layout.repo)
}

fn inspect_locked(
    source: Option<PathBuf>,
    links_only: bool,
    adapter: Option<String>,
    owned: bool,
) -> Result<Facts, Error> {
    let home = required_home()?;
    let mut settings = settings(&home, adapter, links_only)?;
    let layout = layout(home, &settings)?;
    let manifest = relocate::manifest(&layout)?;
    let lock = relocate::owner(&layout, owned)?;
    let blocked = lock.is_some() || (links_only && manifest.is_none());
    let checkout = inspect_checkout(&layout, blocked)?;
    let inputs = if blocked || checkout.refusal().is_some() {
        Inputs::default()
    } else {
        let source = Source::select(source, &layout, &checkout)?;
        let known = manifest.as_ref();
        gather(&layout, &mut settings, &source, known, links_only)?
    };
    let (switching, relocation) = relocate::plan(&layout, blocked || links_only)?;
    Ok(Facts {
        switching,
        relocation,
        shared_skills_alias: files::shared_skills_alias(&layout),
        layout,
        settings,
        checkout,
        links_only,
        manifest,
        lock,
        entries: inputs.entries,
        inventory: inputs.inventory,
        instructions: inputs.instructions,
        integration: inputs.integration,
        units: inputs.units,
    })
}

mod conversions;
mod notices;
#[cfg(test)]
mod tests;
pub(crate) use notices::hints;
pub(crate) use session::repair;
mod registration;
pub(crate) use apply::radar_choice;
pub(crate) use registration::register;
pub(crate) mod chrome;
pub(crate) use settings::repo_path;

fn integrations(
    layout: &Layout,
    source: &Source,
    settings: &Settings,
    links_only: bool,
) -> Result<Integration, Error> {
    let mut integration = if links_only {
        Integration::default()
    } else {
        machine::integration(layout, source, settings.herdr)?
    };
    if !links_only {
        integration.claude_version = claude_version();
    }
    if settings.herdr && !links_only {
        integration.keys = apply::keys::changes(layout, settings)?;
    }
    registration::inspect(&mut integration, layout, settings)?;
    Ok(integration)
}

fn claude_version() -> Option<semver::Version> {
    let bin = which::which("claude").ok()?;
    let output = child::run(bin, |cmd| cmd.arg("--version")).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = std::str::from_utf8(&output.stdout).ok()?;
    semver::Version::parse(text.split_whitespace().next()?.trim_start_matches('v')).ok()
}

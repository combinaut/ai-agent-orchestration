use std::{io, path::PathBuf};

mod action;
mod render;
pub(crate) use render::documents;
pub(crate) mod config;
mod facts;
pub(crate) const WATCHER_HOME_NOTICE: &str =
    "Background watchers were not registered because the home folder is not the account's own.";
mod hook_failure;
pub(crate) mod hooks;
mod kit;
pub(crate) use hook_failure::guard_failure_notices;
pub(crate) use kit::{check_command_rules, check_rules, kit_checks, problem};
mod links;
mod rules;
mod services;
pub(crate) mod tools;
pub(crate) use hooks::{agy::prune_agy, quote, scripts};
pub(crate) use services::{chrome, substitute};

pub(crate) use action::{Action, HerdrHook};
pub(crate) use facts::{
    Checkout, Destination, Entry, Facts, Herdr, Instructions, Integration, Inventory, Layout,
    Sidebar, System, Units,
};

#[derive(Default, PartialEq, Eq)]
pub(crate) enum WatcherHome {
    #[default]
    Account,
    Foreign,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(transparent)]
    Settings(#[from] crate::SettingsError),
    #[error("{0}")]
    Refused(String),
    #[error("{0}: {1}")]
    Read(PathBuf, #[source] io::Error),
    #[error("{0}")]
    Probe(String),
    #[error("Failed: watcher service errors. Run orch setup again.\n{0}")]
    Services(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub(crate) const PLUGINS: [&str; 7] = [
    "todo", "settings", "usage", "update", "quota", "remote", "agents",
];

fn plugin(facts: &Facts, name: &str, actions: &mut Vec<Action>) {
    let id = format!("combinaut.{name}");
    let path = facts.layout.repo.join(format!("env/herdr/{name}-plugin"));
    let enabled =
        (name != "remote" || cfg!(feature = "remote")) && !facts.settings.disabled.contains(name);
    let source = facts.integration.plugins.get(&id);
    if enabled && source == Some(&format!("local:{}", path.display())) {
        if name == "agents" && retry_sidebar(facts) {
            actions.push(Action::StartSidebar);
        }
        return;
    }
    if !enabled && source.is_some() {
        actions.push(Action::UnlinkPlugin(id));
    }
    if enabled {
        actions.push(Action::Plugin(path));
    }
}

fn retry_sidebar(facts: &Facts) -> bool {
    let dir = facts.layout.orch.join("state/sidebar");
    facts.integration.sidebar == Sidebar::Ready
        && (facts.integration.retry_sidebar
            || facts
                .relocation
                .iter()
                .any(|(_, dest)| dest.starts_with(&dir)))
}

fn herdr_runtime(facts: &Facts, actions: &mut Vec<Action>) {
    if facts.integration.herdr == Herdr::Install {
        actions.push(Action::Write(facts.layout.home.join(".local/bin/herdr")));
    }
    for &hook in &facts.integration.herdr_hooks {
        if hook.enabled(&facts.settings) {
            actions.push(Action::InstallHerdrHook(hook));
        }
    }
}

fn environment(facts: &Facts, actions: &mut Vec<Action>) {
    if !facts.settings.herdr {
        return;
    }
    herdr_runtime(facts, actions);
    plugins(facts, actions);
    if let Some((path, _)) = &facts.integration.keys {
        actions.push(Action::Write(path.clone()));
    }
    if facts.integration.sidebar == Sidebar::ManagedRadar {
        actions.push(Action::RetireRadar);
    } else if matches!(
        facts.integration.sidebar,
        Sidebar::LocalRadar | Sidebar::GithubRadar
    ) {
        actions.push(Action::StartSidebar);
    }
    if let Some(path) = &facts.integration.font {
        actions.push(Action::Write(path.clone()));
    }
}

fn plugins(facts: &Facts, actions: &mut Vec<Action>) {
    for name in PLUGINS {
        if name == "agents" && facts.integration.sidebar == Sidebar::Unavailable {
            continue;
        }
        plugin(facts, name, actions);
    }
}

pub(crate) fn plan(facts: &Facts) -> Vec<Action> {
    stages(facts).into_iter().flatten().collect()
}

pub(crate) fn stages(facts: &Facts) -> [Vec<Action>; 5] {
    let mut steps = std::array::from_fn(|_| Vec::new());
    if let Some(reason) = facts.refusal() {
        steps[0].push(Action::Refuse(reason));
        return steps;
    }
    match facts.checkout {
        Checkout::Missing => steps[0].push(Action::Clone(facts.layout.repo.clone())),
        Checkout::Behind => steps[0].push(Action::Update(facts.layout.repo.clone())),
        _ => (),
    }
    steps[0].extend(
        facts
            .relocation
            .iter()
            .map(|(old, new)| Action::Relocate(old.clone(), new.clone())),
    );
    links::sync(facts, &mut steps[0]);
    if !facts.links_only {
        configure(facts, &mut steps[1]);
        environment(facts, &mut steps[2]);
        services::sync(facts, &mut steps[3]);
    }
    rules::sync(facts, &mut steps[4]);
    steps
}

pub(crate) use links::{ordered, targets};

#[cfg(test)]
mod tests;
pub(crate) use rules::{END, START};
mod repair;
pub(crate) use repair::Repair;
pub(crate) mod pr_tabs;

fn configure(facts: &Facts, actions: &mut Vec<Action>) {
    facts.settings.plan(facts, actions);
    if facts.units.copy_state {
        actions.push(Action::CopyState(
            facts.layout.claude().join("coordinator/v2"),
        ));
    }
    services::chrome(facts, actions);
    if facts.switching {
        actions.push(Action::Activate(facts.layout.orch.clone()));
    }
    hooks::merge(facts, actions);
    hooks::codex::sync(facts, actions);
}

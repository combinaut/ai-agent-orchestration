use super::Action;
use std::path::Path;

pub(super) struct Group {
    pub title: &'static str,
    pub rows: Vec<(usize, String)>,
    pub registers_services: bool,
    pub hooks: Vec<&'static str>,
}

fn file(p: &Path) -> &'static str {
    if p.ends_with("herdr/config.toml")
        || p.ends_with("bin/herdr")
        || p.ends_with("HerdrSidebarIcons-Regular.ttf")
    {
        return "Herdr";
    }
    if p.ends_with("settings.json") || p.ends_with("hooks.json") {
        return "Hooks";
    }
    if p.ends_with(".registered-revision")
        || p.extension()
            .is_some_and(|s| s == "plist" || s == "timer" || s == "service")
    {
        return "Watchers";
    }
    if p.ends_with("settings.toml") {
        return "Settings";
    }
    "Skills and files"
}

fn group(a: &Action) -> &'static str {
    match a {
        Action::Clone(_) | Action::Update(_) => "Get the kit",
        Action::CopyState(_) | Action::Activate(_) | Action::Relocate(..) => {
            "Move orchestration data"
        }
        Action::Directory(_) => "Folders",
        Action::Merge(..) => "Hooks",
        Action::Register(_) | Action::Restart(_) | Action::Stop(_) => "Watchers",
        Action::Plugin(_)
        | Action::UnlinkPlugin(_)
        | Action::RetireRadar
        | Action::StartSidebar
        | Action::InstallHerdrHook(_) => "Herdr",
        Action::Write(p) | Action::Backup(p) | Action::Remove(p) => file(p),
        _ => "Skills and files",
    }
}

pub(super) fn groups(actions: &[Action]) -> Vec<Group> {
    let mut result: Vec<Group> = vec![];
    for (i, a) in actions.iter().enumerate() {
        let title = group(a);
        let row = (i, a.to_string().replace('\t', "  "));
        let registers_services = matches!(a, Action::Register(_));
        let hook = match a {
            Action::InstallHerdrHook(hook) => Some(hook.label()),
            _ => None,
        };
        if let Some(g) = result.iter_mut().find(|g| g.title == title) {
            g.rows.push(row);
            g.registers_services |= registers_services;
            g.hooks.extend(hook);
        } else {
            result.push(Group {
                title,
                rows: vec![row],
                registers_services,
                hooks: hook.into_iter().collect(),
            });
        }
    }
    result
}

impl Group {
    pub(super) fn progress(&self, index: usize) -> String {
        if let Some((_, text)) = self.rows.iter().find(|(n, _)| *n == index) {
            return format!("● {}   {text}", self.title);
        }
        let state = if self.rows.last().is_some_and(|(n, _)| *n < index) {
            "✔"
        } else {
            "○"
        };
        format!("{state} {}", self.title)
    }
}

use crate::domain::setup::{Entry, Facts, ordered};

pub(super) fn linked(facts: &Facts) -> usize {
    ordered(&facts.layout, &facts.inventory)
        .filter(|(p, to)| {
            !facts.skill_collision(p)
                && matches!(facts.entries.get(p),Some(Entry::Link{target,..}) if target==to)
        })
        .count()
}

pub(super) fn refusals(actions: &[Action]) -> Vec<String> {
    actions
        .iter()
        .filter_map(|action| match action {
            Action::Refuse(reason) => Some(format!("  {reason}")),
            _ => None,
        })
        .collect()
}

pub(super) fn summary(actions: &[Action], linked: usize) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for action in actions {
        let noun = match action {
            Action::Move(..) | Action::Relocate(..) => "move",
            Action::Write(_) => "write",
            Action::Link(..) => "link",
            Action::Backup(_) => "backup",
            Action::Directory(_) => "folder",
            Action::Merge(..) => "merge",
            Action::Remove(_) => "removal",
            Action::Refuse(_) => "refusal",
            _ => "other change",
        };
        *counts.entry(noun).or_insert(0usize) += 1;
    }
    let mut parts = vec![];
    if actions.is_empty() {
        parts.push("Everything is up to date".into());
    }
    for (noun, count) in counts {
        let plural = if count == 1 { "" } else { "s" };
        parts.push(format!("{count} {noun}{plural}"));
    }
    if linked > 0 {
        parts.push(format!("{linked} already linked"));
    }
    format!("Plan: {}", parts.join(", "))
}

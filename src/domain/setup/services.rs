use super::{Action, Destination, Entry, Facts, System};
use regex::Regex;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn enabled(facts: &Facts, path: &Path) -> bool {
    let platform = match facts.layout.system {
        System::Mac => "macos",
        System::Linux => "linux",
    };
    let legacy = path.starts_with(format!("coordinator/service/{platform}"));
    if !(legacy && (facts.settings.families.legacy || facts.units.legacy_repo.is_some())
        || path.starts_with(format!("coordinator/watchers/service/{platform}")))
    {
        return false;
    }
    let Some(name) = path.file_name() else {
        return false;
    };
    let unit = name.to_string_lossy();
    let needs_author = unit.contains("-audit.") || unit.contains("-pulls.");
    (!needs_author || facts.settings.families.author)
        && (!unit.contains("-usage.") || facts.settings.families.usage)
}

fn selected(facts: &Facts) -> BTreeMap<PathBuf, PathBuf> {
    if !facts.settings.services_enabled() {
        return BTreeMap::new();
    }
    facts
        .inventory
        .sources
        .iter()
        .filter(|(dest, path)| {
            matches!(dest, Destination::Claude) && path.extension().is_some_and(|s| s == "template")
        })
        .filter(|(_, path)| enabled(facts, path))
        .filter_map(|(_, path)| {
            let rendered = facts.layout.claude().join(path).with_extension("");
            Some((
                facts.units.service_dir.join(rendered.file_name()?),
                rendered,
            ))
        })
        .collect()
}

pub(crate) fn substitute(facts: &Facts, key: &str) -> Option<String> {
    let home = facts.layout.home.to_string_lossy();
    let value = match key {
        "HOME" => Some(facts.layout.orch.display().to_string()),
        "CONFIG" => Some(facts.settings.path.display().to_string()),
        "LEGACY_MAP_REPO" if facts.units.legacy_repo.is_some() => facts
            .units
            .legacy_repo
            .as_ref()
            .map(|p| p.display().to_string()),
        "CLAUDE_DIR" => Some(facts.layout.claude().display().to_string()),
        _ => facts
            .settings
            .placeholders
            .get(&format!("ORCH_{key}"))
            .cloned(),
    };
    let value = value?;
    let value = value.replace("${HOME}", &home).replace("$HOME", &home);
    let escaped = match facts.layout.system {
        System::Mac => value.replace('&', "&amp;").replace('<', "&lt;"),
        System::Linux => value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "$$")
            .replace('%', "%%"),
    };
    Some(escaped)
}

fn matches_template(facts: &Facts, template: &str, text: &str) -> bool {
    let mut rest = template;
    let mut pattern = String::from(r"\A");
    while let Some((literal, tail)) = rest.split_once("@ORCH_") {
        pattern.push_str(&regex::escape(literal));
        let Some((key, after)) = tail.split_once('@') else {
            return false;
        };
        pattern.push_str(
            &substitute(facts, key).map_or_else(|| "[^\n]+".into(), |s| regex::escape(&s)),
        );
        rest = after;
    }
    pattern.push_str(&regex::escape(rest));
    pattern.push_str(r"\z");
    Regex::new(&pattern).is_ok_and(|re| re.is_match(text))
}

fn chrome(facts: &Facts, out: &mut Vec<Action>) {
    let Some(profile) = &facts.integration.chrome else {
        return;
    };
    let launcher = facts.layout.orch.join("state/pr-tabs/pr-tabs-host");
    let manifest = profile.join("NativeMessagingHosts/orch.pr_tabs.json");
    if facts.integration.host_needs_mode
        || facts
            .integration
            .host
            .as_ref()
            .is_none_or(|host| facts.content(&launcher) != Some(host.script.as_str()))
    {
        facts.write_with_backup(launcher.clone(), out);
    }
    let expected = match &facts.integration.host {
        Some(host) => serde_json::to_value(&host.contents).ok(),
        None => super::pr_tabs::Manifest::new(launcher)
            .ok()
            .and_then(|manifest| serde_json::to_value(manifest).ok()),
    };
    if facts
        .content(&manifest)
        .and_then(|s| serde_json::from_str(s).ok())
        != expected
        || expected.is_none()
    {
        facts.write_with_backup(manifest, out);
    }
}

pub(super) fn sync(facts: &Facts, out: &mut Vec<Action>) {
    chrome(facts, out);
    if facts.units.home_mismatch() || facts.units.herdr_missing {
        return;
    }
    let units = selected(facts);
    let marker = facts
        .layout
        .claude()
        .join("coordinator/watchers/.registered-revision");
    let updated = facts
        .content(&marker)
        .is_none_or(|s| s.trim() != facts.units.revision)
        || facts.settings.needs_write;
    let stale = facts
        .units
        .services
        .keys()
        .filter(|p| !facts.units.migration_pending && !units.contains_key(*p));
    out.extend(stale.flat_map(|p| [Action::Stop(p.clone()), Action::Remove(p.clone())]));
    if units.is_empty() {
        if !facts.units.migration_pending && facts.entries.contains_key(&marker) {
            out.push(Action::Remove(marker));
        }
        return;
    }
    for (installed, rendered) in units {
        register(facts, &installed, rendered, updated, out);
    }
    if updated && !facts.units.migration_pending {
        out.push(Action::Write(marker));
    }
}

fn register(
    facts: &Facts,
    installed: &Path,
    rendered: PathBuf,
    updated: bool,
    out: &mut Vec<Action>,
) {
    let changed = match facts.entries.get(&rendered) {
        Some(Entry::File(text)) => facts
            .units
            .templates
            .get(&rendered)
            .is_some_and(|t| !matches_template(facts, t, text)),
        _ => true,
    };
    if changed {
        facts.write_with_backup(rendered.clone(), out);
    }
    if facts.units.migration_pending {
        return;
    }
    let copy = facts.layout.system == System::Mac
        && (changed || facts.content(installed) != facts.content(&rendered));
    if copy {
        if facts.entries.contains_key(installed)
            && facts.units.services.get(installed) == Some(&true)
        {
            out.push(Action::Stop(installed.to_owned()));
        }
        out.push(Action::Write(installed.to_owned()));
    }
    if facts.switching || changed || copy || facts.units.services.get(installed) != Some(&true) {
        out.push(Action::Register(rendered));
    } else if updated && rendered.starts_with(facts.layout.claude().join("coordinator/watchers")) {
        out.push(Action::Restart(rendered));
    }
}

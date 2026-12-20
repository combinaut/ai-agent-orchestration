use super::{Action, Destination, Entry, Facts, System};
use regex::Regex;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

fn enabled(f: &Facts, path: &Path) -> bool {
    let platform = match f.layout.system {
        System::Mac => "macos",
        System::Linux => "linux",
    };
    let legacy = path.starts_with(format!("coordinator/service/{platform}"));
    if !(legacy && (f.settings.families.legacy || f.units.legacy_scan)
        || path.starts_with(format!("coordinator/watchers/service/{platform}")))
    {
        return false;
    }
    let Some(name) = path.file_name() else {
        return false;
    };
    let unit = name.to_string_lossy();
    let needs_author = unit.contains("-audit.") || unit.contains("-pulls.");
    (!needs_author || f.settings.families.author)
        && (!unit.contains("-usage.") || f.settings.families.usage)
}

fn selected(f: &Facts) -> BTreeMap<PathBuf, PathBuf> {
    if !f.settings.services {
        return BTreeMap::new();
    }
    f.inventory
        .sources
        .iter()
        .filter(|(dest, path)| {
            matches!(dest, Destination::Claude) && path.extension().is_some_and(|s| s == "template")
        })
        .filter(|(_, path)| enabled(f, path))
        .filter_map(|(_, path)| {
            let rendered = f.layout.claude().join(path).with_extension("");
            Some((f.units.service_dir.join(rendered.file_name()?), rendered))
        })
        .collect()
}

fn placeholder(f: &Facts, key: &str) -> String {
    let home = f.layout.home.to_string_lossy();
    let value = match key {
        "CONFIG" => Some(f.settings.path.display().to_string()),
        "CLAUDE_DIR" => Some(f.layout.claude().display().to_string()),
        _ => f.settings.placeholders.get(&format!("ORCH_{key}")).cloned(),
    };
    let Some(value) = value else {
        return "[^\n]+".into();
    };
    let value = value.replace("${HOME}", &home).replace("$HOME", &home);
    let escaped = match f.layout.system {
        System::Mac => value.replace('&', "&amp;").replace('<', "&lt;"),
        System::Linux => value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('$', "$$")
            .replace('%', "%%"),
    };
    regex::escape(&escaped)
}

fn matches_template(f: &Facts, template: &str, text: &str) -> bool {
    let mut rest = template;
    let mut pattern = String::from(r"\A");
    while let Some((literal, tail)) = rest.split_once("@ORCH_") {
        pattern.push_str(&regex::escape(literal));
        let Some((key, after)) = tail.split_once('@') else {
            return false;
        };
        pattern.push_str(&placeholder(f, key));
        rest = after;
    }
    pattern.push_str(&regex::escape(rest));
    pattern.push_str(r"\z");
    Regex::new(&pattern).is_ok_and(|re| re.is_match(text))
}

fn chrome(f: &Facts, out: &mut Vec<Action>) {
    let Some(profile) = &f.integration.chrome else {
        return;
    };
    let launcher = f.layout.claude().join("chrome-pr-tabs/pr-tabs-host");
    let manifest = profile.join("NativeMessagingHosts/orch.pr_tabs.json");
    if !f.content(&launcher).is_some_and(|s| {
        s.contains(&super::hooks::quote(&f.settings.path)) && s.contains("pr_tabs_host.py")
    }) {
        f.replace(launcher.clone(), out);
    }
    let expected = serde_json::json!({
        "name":"orch.pr_tabs", "description":"gh access for the PR tabs extension",
        "path":launcher, "type":"stdio",
        "allowed_origins":["chrome-extension://dkchnpimpkalielhfanmgikajmfconfa/"]
    });
    if f.content(&manifest)
        .and_then(|s| serde_json::from_str(s).ok())
        != Some(expected)
    {
        f.replace(manifest, out);
    }
}

pub(super) fn sync(f: &Facts, out: &mut Vec<Action>) {
    chrome(f, out);
    let units = selected(f);
    let marker = f
        .layout
        .claude()
        .join("coordinator/watchers/.registered-revision");
    let updated = f
        .content(&marker)
        .is_none_or(|s| s.trim() != f.units.revision)
        || f.settings.needs_write;
    let stale = f
        .units
        .services
        .keys()
        .filter(|p| !f.units.migration_pending && !units.contains_key(*p));
    out.extend(stale.flat_map(|p| [Action::Stop(p.clone()), Action::Remove(p.clone())]));
    if units.is_empty() {
        return;
    }
    for (installed, rendered) in units {
        register(f, &installed, rendered, updated, out);
    }
    if updated && !f.units.migration_pending {
        out.push(Action::Write(marker));
    }
}

fn register(f: &Facts, installed: &Path, rendered: PathBuf, updated: bool, out: &mut Vec<Action>) {
    let changed = match f.entries.get(&rendered) {
        Some(Entry::File(text)) => f
            .units
            .templates
            .get(&rendered)
            .is_some_and(|t| !matches_template(f, t, text)),
        _ => true,
    };
    if changed {
        f.replace(rendered.clone(), out);
    }
    if f.units.migration_pending {
        return;
    }
    let copy =
        f.layout.system == System::Mac && (changed || f.content(installed) != f.content(&rendered));
    if copy {
        out.push(Action::Write(installed.to_owned()));
    }
    if changed || copy || f.units.services.get(installed) != Some(&true) {
        out.push(Action::Register(rendered));
    } else if updated && rendered.starts_with(f.layout.claude().join("coordinator/watchers")) {
        out.push(Action::Restart(rendered));
    }
}

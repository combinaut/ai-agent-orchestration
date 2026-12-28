use super::{Error, legacy::RepoName};
use crate::domain::settings;
use std::{collections::BTreeMap, path::PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Table, value};
type Variables = BTreeMap<String, String>;
type Layers = BTreeMap<String, DocumentMut>;

pub(super) fn legacy_rule(pattern: &str) -> toml_edit::Table {
    use toml_edit::{Array, Table, value};
    let mut rule = Table::new();
    rule.insert("kind", value("LEGACY"));
    rule.insert("pattern", value(pattern));
    rule.insert("paths", value(Array::from_iter(["**"])));
    rule
}

pub(super) fn rename(vars: &mut Variables) -> Vec<String> {
    let mut messages = vec![];
    for (old, new) in [
        ("ORCH_V2_PR_SCOPE", "ORCH_WATCHERS_PR_SCOPE"),
        ("ORCH_V2_LAUNCHD", "ORCH_WATCHERS_SERVICE"),
        ("ORCH_V2_PRIMARY_REPO", "ORCH_WATCHERS_PRIMARY_REPO"),
        ("ORCH_V2_WORKER_MODEL", "ORCH_WATCHERS_WORKER_MODEL"),
    ] {
        if let Some(v) = vars.remove(old)
            && !vars.contains_key(new)
        {
            vars.insert(new.into(), v);
            messages.push(format!("renamed {old} to {new}"));
        }
    }
    report_unknown(vars, &mut messages);
    messages
}
fn report_unknown(vars: &Variables, messages: &mut Vec<String>) {
    let special = [
        "ORCH_PR_REPOS",
        "ORCH_GIT_WATCH_REPOS",
        "ORCH_BIG_REPO_REMOTES",
        "ORCH_LEGACY_REPOS",
        "ORCH_LEGACY_EXTRA_PATTERN",
        "ORCH_LEGACY_EXEMPT_PATHS",
    ];
    let unknown = vars
        .keys()
        .filter(|k| {
            k.starts_with("ORCH_")
                && !special.contains(&k.as_str())
                && !settings::settings().any(|s| s.env == *k)
        })
        .cloned()
        .collect::<Vec<_>>();
    if !unknown.is_empty() {
        messages.push(format!(
            "not converted (unknown keys): {}",
            unknown.join(", ")
        ));
    }
}
fn get<'a>(vars: &'a Variables, key: &str) -> &'a str {
    vars.get(key).map_or("", String::as_str)
}

fn section<'a>(doc: &'a mut DocumentMut, name: &str) -> &'a mut toml_edit::Item {
    doc.as_table_mut()
        .entry(name)
        .or_insert(toml_edit::Item::Table(Table::new()))
}
fn legacy(vars: &Variables, doc: &mut DocumentMut) {
    section(doc, "legacy")["scan"] = value(true);
    let pattern = get(vars, "ORCH_LEGACY_EXTRA_PATTERN");
    if !pattern.is_empty() {
        let mut rules = ArrayOfTables::new();
        rules.push(legacy_rule(pattern));
        section(doc, "legacy")["rules"] = toml_edit::Item::ArrayOfTables(rules);
    }
    let paths: Array = get(vars, "ORCH_LEGACY_EXEMPT_PATHS")
        .split_whitespace()
        .collect();
    if !paths.is_empty() {
        section(doc, "legacy")["exempt"] = value(paths);
    }
}

fn focus(vars: &Variables, repos: &mut Layers) {
    let primary = get(vars, "ORCH_WATCHERS_PRIMARY_REPO");
    let targets = if !primary.is_empty() {
        vec![primary.to_owned()]
    } else if repos.is_empty() {
        get(vars, "ORCH_PR_REPOS")
            .split_whitespace()
            .take(1)
            .map(String::from)
            .collect()
    } else {
        repos.keys().cloned().collect()
    };
    for (key, name) in [
        ("pattern", "ORCH_FOCUS_PATTERN"),
        ("architect", "ORCH_FOCUS_ARCHITECT"),
    ] {
        if let Some(v) = vars.get(name) {
            set_focus(repos, &targets, key, v);
        }
    }
}
fn set_focus(repos: &mut Layers, targets: &[String], key: &str, v: &str) {
    for target in targets {
        section(repos.entry(target.clone()).or_default(), "focus")[key] = value(v);
    }
}

pub(super) fn layers(
    vars: &Variables,
    notices: &mut Vec<String>,
) -> Result<BTreeMap<PathBuf, String>, Error> {
    let mut repos = Layers::new();
    for repo in get(vars, "ORCH_BIG_REPO_REMOTES").split_whitespace() {
        section(repos.entry(repo.into()).or_default(), "guard")["big_repo"] = value(true);
    }
    for repo in get(vars, "ORCH_LEGACY_REPOS").split_whitespace() {
        legacy(vars, repos.entry(repo.into()).or_default());
        notices.push(format!(
            "{repo}: legacy.scan has no built-in rules; add the [[legacy.rules]] this repo needs"
        ));
    }
    if let Some(gates) = vars.get("ORCH_MERGE_GATE_CHECKS") {
        let checks: Array = gates
            .split('|')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        for repo in get(vars, "ORCH_PR_REPOS").split_whitespace() {
            section(repos.entry(repo.into()).or_default(), "audit")["merge_gate_checks"] =
                value(checks.clone());
        }
    }
    focus(vars, &mut repos);
    repos
        .into_iter()
        .map(|(repo, doc)| {
            let path = repo.parse::<RepoName>()?.snippet();
            let body =
                format!("# Repo settings for {repo}, converted from orchestration.env.\n\n{doc}");
            settings::repo(&repo, &body, true)?;
            Ok((path, body))
        })
        .collect()
}

use super::{Result, name, owner};
use crate::domain::settings::Values;
use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) fn reply(values: &Values) -> Result<Value> {
    let org = &values["ORCH_PR_TABS_ORG"];
    let repo = &values["ORCH_PR_TABS_DEFAULT_REPO"];
    if !org.is_empty() && !owner(org) {
        return Err(
            "ORCH_PR_TABS_ORG must be a GitHub owner name (1-39 letters, digits, or hyphens)"
                .into(),
        );
    }
    if !repo.is_empty() && !name(repo) {
        return Err("ORCH_PR_TABS_DEFAULT_REPO must be a GitHub repository name (1-100 letters, digits, underscores, dots, or hyphens)".into());
    }
    let mut seen = HashSet::new();
    let mut repos = Vec::new();
    for item in
        std::iter::once(repo.as_str()).chain(values["ORCH_PR_TABS_REPOS"].split(',').map(str::trim))
    {
        if item.is_empty() {
            continue;
        }
        if !name(item) {
            return Err("ORCH_PR_TABS_REPOS must be comma-separated GitHub repository names (1-100 letters, digits, underscores, dots, or hyphens each)".into());
        }
        if seen.insert(item.to_ascii_lowercase()) {
            repos.push(item);
        }
    }
    Ok(
        json!({"ok": true, "org": org, "defaultRepo": repo, "repos": repos, "openAll": values["ORCH_PR_TABS_OPEN_ALL"]}),
    )
}

use super::{
    Error, Git, Result, Work,
    discovery::{Remote, remote},
};
use crate::domain::agents::{Herdr, architect::live_architect, name_format::NameFormat};
use regex::Regex;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

#[derive(Default, Serialize)]
pub(crate) struct Owners {
    pub names: BTreeMap<String, String>,
    ambiguous: BTreeSet<String>,
}
impl Owners {
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.names.contains_key(name) || self.ambiguous.contains(name)
    }

    fn add(&mut self, key: &str, label: &str) {
        if self.ambiguous.contains(key) {
            return;
        }
        if self.names.get(key).is_some_and(|old| old != label) {
            self.names.remove(key);
            self.ambiguous.insert(key.into());
            return;
        }
        self.names.insert(key.into(), label.into());
    }
    pub(crate) fn status(&mut self, owner: &str, text: &str) {
        for line in text
            .lines()
            .skip_while(|s| !s.trim_end().eq_ignore_ascii_case("## open prs"))
            .skip(1)
            .take_while(|s| !s.starts_with("## "))
        {
            self.links(owner, line);
        }
    }
    fn links(&mut self, owner: &str, line: &str) {
        static LINK: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)https://github\.com/([a-z0-9_.-]+/[a-z0-9_.-]+)/pull/([1-9][0-9]*)")
                .unwrap_or_else(|_| unreachable!())
        });
        for m in LINK.captures_iter(line) {
            let tail = &line[m.get(0).map_or(line.len(), |s| s.end())..];
            if tail.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                continue;
            }
            self.add(&format!("{}#{}", m[1].to_lowercase(), &m[2]), owner);
        }
    }
}
pub(crate) fn architects(client: &impl Herdr) -> Result<Owners> {
    let data = client.query(&["agent", "list"])?;
    let error = || Error::Unavailable("agents is not a list of records".into());
    let rows = data["agents"].as_array().ok_or_else(error)?;
    from_agents(rows, &client.name_format()).ok_or_else(error)
}

pub(crate) fn from_agents(rows: &[serde_json::Value], format: &NameFormat) -> Option<Owners> {
    let mut owners = Owners::default();
    for row in rows {
        if !row.is_object() {
            return None;
        }
        if live_architect(row) {
            architect(&mut owners, row, format);
        } else if format.is_bare() {
            exclude_worker_names(&mut owners, row);
        }
    }
    Some(owners)
}
fn exclude_worker_names(owners: &mut Owners, row: &serde_json::Value) {
    for key in ["name", "terminal_title_stripped", "terminal_title"] {
        let value = crate::domain::agents::text(row, key);
        if !value.is_empty() {
            owners.names.remove(value);
            owners.ambiguous.insert(value.into());
        }
    }
}
fn architect(owners: &mut Owners, row: &serde_json::Value, format: &NameFormat) {
    let (Some(name), Some(id)) = (row["name"].as_str(), row["workspace_id"].as_str()) else {
        return;
    };
    if name.is_empty() || id.is_empty() {
        return;
    }
    owners.add(name, id);
    if let Some(title) = row["terminal_title_stripped"]
        .as_str()
        .filter(|s| !s.is_empty())
    {
        owners.add(title, id);
    }
    if *format == NameFormat::default() {
        return;
    }
    let title = crate::domain::agents::text(row, "terminal_title_stripped");
    if let Some(area) = format.read(title).or_else(|| format.read(name)) {
        owners.add(&NameFormat::default().show(&area), id);
        owners.add(&format.show(&area), id);
    }
}
pub(crate) fn branches(work: &Work, git: &impl Git) -> Result<BTreeMap<String, String>> {
    let labels = work
        .workspaces
        .iter()
        .map(|row| (row.id.as_str(), &row.label))
        .collect::<BTreeMap<_, _>>();
    branch_owners(work, git, |id| labels.get(id).map(|s| s.as_str()))
}
pub(crate) fn branch_ids(work: &Work, git: &impl Git) -> Result<BTreeMap<String, String>> {
    branch_owners(work, git, Some)
}
fn branch_owners<'a>(
    work: &'a Work,
    git: &impl Git,
    resolve: impl Fn(&'a str) -> Option<&'a str>,
) -> Result<BTreeMap<String, String>> {
    let mut owners = Owners::default();
    for row in &work.workspaces {
        let label = row
            .owner
            .as_deref()
            .and_then(&resolve)
            .filter(|s| !s.is_empty());
        let (Some(label), Some(path)) = (label, row.tree.checkout.as_deref()) else {
            continue;
        };
        if let Some(key) = head(git, path)? {
            owners.add(&key, label);
        }
    }
    Ok(owners.names)
}
pub(crate) fn head(git: &impl Git, path: &str) -> Result<Option<String>> {
    let branch = match git.query(path, &["symbolic-ref", "--quiet", "HEAD"]) {
        Ok(s) => s,
        Err(e) if e.code == Some(1) || e.gone() => return Ok(None),
        Err(e) => return Err(e.unreadable("branch", path)),
    };
    let branch = branch.strip_prefix("refs/heads/").unwrap_or(&branch);
    if branch.is_empty() {
        return Ok(None);
    }
    let Remote::Github(repo) = remote(git, path, "origin")? else {
        return Ok(None);
    };
    Ok(Some(format!("{}:{branch}", repo.key())))
}

pub(crate) fn github_remote(git: &impl Git, path: &str, name: &str) -> Result<Option<String>> {
    match remote(git, path, name)? {
        Remote::Github(repo) => Ok(Some(repo.key())),
        Remote::Other => Ok(None),
        Remote::Gone => Err(Error::Unavailable(format!("missing clone {path}"))),
    }
}

pub(crate) fn github_remotes(git: &impl Git, path: &str) -> Result<Vec<String>> {
    let mut repos = vec![];
    for name in ["origin", "upstream"] {
        if let Remote::Github(repo) = remote(git, path, name)?
            && !repos.contains(&repo.key())
        {
            repos.push(repo.key());
        }
    }
    Ok(repos)
}

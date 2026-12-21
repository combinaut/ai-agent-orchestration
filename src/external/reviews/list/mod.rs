pub(crate) mod clones;
pub(crate) mod ledger;
pub(crate) mod watch;
use super::{Read, Result, error, records};
use crate::{
    domain::reviews::{
        gate::field,
        github::Error,
        list::{
            self, Bucket, display,
            queue::{OFF, Queue},
        },
    },
    external::{
        github::{Client, now},
        settings,
    },
};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::HashMap;
pub(crate) struct Scope {
    pub query: String,
    pub label: String,
}
impl Read<'_> {
    pub(crate) fn text(&self, args: &[&str]) -> Result<String> {
        let bytes = self.bytes(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())?;
        Ok(String::from_utf8(bytes).map_err(error)?.trim().into())
    }
    pub(crate) fn scope(&self, all: bool, repo: Option<&str>, org: Option<&str>) -> Result<Scope> {
        let (query, label) = match (all, repo, org) {
            (true, _, _) => (String::new(), "all repos".into()),
            (_, None, Some(org)) => (format!("org:{org}"), format!("org {org}")),
            (_, Some(repo), org) => {
                let name = if repo.contains('/') {
                    repo.into()
                } else {
                    let owner = org.ok_or(error(
                        "--repo without an owner needs --org, or pass owner/name",
                    ))?;
                    format!("{owner}/{repo}")
                };
                (format!("repo:{name}"), name)
            }
            _ => self.default_scope()?,
        };
        Ok(Scope { query, label })
    }
    fn default_scope(&self) -> Result<(String, String)> {
        let result = self.text(&[
            "repo",
            "view",
            "--json",
            "nameWithOwner",
            "--jq",
            ".nameWithOwner",
        ]);
        if !matches!(result, Err(Error::NoRepository(_))) {
            let name = result?;
            return Ok((format!("repo:{name}"), name));
        }
        let name = settings::values().map_err(error)?["ORCH_WATCHERS_PR_SCOPE"].clone();
        let label = if name.is_empty() {
            "all repos".into()
        } else {
            name.clone()
        };
        Ok((name, label))
    }
    fn search(&self, filter: &str, scope: &str, me: &str) -> Result<Vec<Value>> {
        let q = format!("q=is:pr is:open {filter} archived:false {scope}");
        let query = include_str!("search.graphql");
        let data = self.json(&[
            "api",
            "graphql",
            "--paginate",
            "--slurp",
            "-H",
            "Accept: application/vnd.github.merge-info-preview+json",
            "-f",
            &format!("query=\n{}", query.trim_end()),
            "-f",
            q.trim_end(),
            "-f",
            &format!("me={me}"),
        ])?;
        let mut entries = vec![];
        for page in data
            .as_array()
            .ok_or_else(|| error("invalid search pages"))?
        {
            let list = page["data"]["search"]["nodes"]
                .as_array()
                .ok_or_else(|| error("invalid search nodes"))?;
            entries.extend(list.iter().filter(|n| !n.is_null()).cloned());
        }
        Ok(entries)
    }
    fn fetch(&self, scope: &Scope) -> Result<(Vec<Value>, String)> {
        let me = self.text(&[
            "api",
            "graphql",
            "-f",
            "query={ viewer { login } }",
            "--jq",
            ".data.viewer.login",
        ])?;
        let requested = self.search("review-requested:@me", &scope.query, &me)?;
        let reviewed = self.search("reviewed-by:@me -review-requested:@me", &scope.query, &me)?;
        Ok((
            list::select(
                requested,
                reviewed,
                &ledger::load().unwrap_or_default(),
                &me,
            ),
            me,
        ))
    }
}
pub(crate) fn model() -> Result<String> {
    let values = settings::values().map_err(error)?;
    if !values["ORCH_PROVIDERS"].split(',').any(|s| s == "codex") {
        return Err(error(OFF));
    }
    ["ORCH_CODEX_WORKER_MODEL","ORCH_CODEX_SMART_MODEL"].iter().filter_map(|k|values.get(*k)).find(|s|!s.is_empty()&&!s.starts_with('<')).cloned().ok_or_else(||error("set models.codex_worker or models.codex_smart (ORCH_CODEX_WORKER_MODEL, ORCH_CODEX_SMART_MODEL) in ~/.claude/orchestration.toml"))
}
fn queue(entries: &[Value], login: &str, model: &str, label: &str) -> Result<Value> {
    let ledger = ledger::load().unwrap_or_default();
    let mut queue = Queue::default();
    let time = Timestamp::now();
    for pr in entries {
        queue.add(pr, &ledger, login, model, time);
    }
    let paths = clones::Clones::new()?;
    let mut cache = HashMap::new();
    for item in &mut queue.entries {
        let repo = field(item, "repo").to_owned();
        let cwd = cache
            .entry(repo.clone())
            .or_insert_with(|| paths.find(&repo));
        item["cwd"] = json!(cwd);
    }
    Ok(
        json!({"scope":label,"model":model,"queue":queue.entries,"blocked":queue.blocked,"stuck":queue.stuck,"skipped":queue.skipped}),
    )
}
pub(crate) fn show(
    client: &Client,
    scope: &Scope,
    dispatch: bool,
    actionable: bool,
) -> Result<String> {
    let label = &scope.label;
    let model = match dispatch.then(model).transpose() {
        Err(e) if e.to_string() == OFF => {
            return Ok(serde_json::to_string_pretty(
                &json!({"scope":label,"model":"","queue":[],"skipped":0,"note":OFF}),
            )?);
        }
        v => v?,
    };
    let api = Read {
        client,
        deadline: Some(now().after(270.)),
    };
    let (mut entries, mut me) = api.fetch(scope)?;
    if entries.iter().any(|p| list::bucket(p) == Bucket::Unknown) {
        (entries, me) = api.fetch(scope)?;
    }
    if let Some(model) = model {
        return Ok(serde_json::to_string_pretty(&queue(
            &entries, &me, &model, label,
        )?)?);
    }
    records::create(&ledger::folder()?)?;
    records::save(
        &ledger::snapshot(&scope.query)?,
        &list::snapshot(&entries, &me),
    )?;
    Ok(display::render(
        &entries,
        label,
        actionable,
        Timestamp::now(),
    ))
}

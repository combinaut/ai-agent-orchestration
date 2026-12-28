use super::{Backend, Result, list, name, owner, truthy};
use serde_json::{Map, Value, json};

const LIMIT: usize = 100;
const PR_NUMBER_LIMIT: u64 = 1_000_000_000;
const PR_FIELDS: &str = "state closedAt title headRefName headRepository { nameWithOwner }";
const SEARCH: &str = concat!(
    "query($q: String!, $n: Int!, $a: String) { search(query: $q, type: ISSUE, first: $n, after: $a) { issueCount",
    " pageInfo { endCursor hasNextPage } nodes { ... on PullRequest { url title headRefName headRepository { nameWithOwner } } } } }"
);

pub(crate) struct Graphql {
    pub(crate) query: String,
    pub(crate) variables: Vec<(String, Value)>,
}

#[derive(Default)]
struct Batch {
    declarations: Vec<String>,
    fields: Vec<String>,
    variables: Vec<(String, Value)>,
}

impl Batch {
    fn repository(&mut self, index: usize, owner: &str, repo: &str) {
        self.push(format!("o{index}"), "String", json!(owner));
        self.push(format!("r{index}"), "String", json!(repo));
    }

    fn push(&mut self, key: String, kind: &str, value: Value) {
        self.declarations.push(format!("${key}: {kind}!"));
        self.variables.push((key, value));
    }

    fn finish(self) -> Graphql {
        Graphql {
            query: format!(
                "query({}) {{ {} }}",
                self.declarations.join(", "),
                self.fields.join(" ")
            ),
            variables: self.variables,
        }
    }
}

fn number(value: &Value, max: u64) -> Option<u64> {
    value.as_u64().filter(|n| (1..=max).contains(n))
}

pub(super) fn states(request: &Value, backend: &impl Backend) -> Result<Value> {
    let prs = list(&request["prs"], LIMIT, "prs", "pull requests")?;
    let mut batch = Batch::default();
    let mut keys = Vec::with_capacity(prs.len());
    for (i, pr) in prs.iter().enumerate() {
        let o = pr["owner"].as_str().filter(|s| name(s));
        let r = pr["repo"].as_str().filter(|s| name(s));
        let (Some(o), Some(r)) = (o, r) else {
            return Err(format!("invalid pull request at index {i}"));
        };
        let n = number(&pr["number"], PR_NUMBER_LIMIT)
            .ok_or_else(|| format!("invalid pull request number at index {i}"))?;
        batch.repository(i, o, r);
        batch.push(format!("n{i}"), "Int", json!(n));
        batch.fields.push(format!("p{i}: repository(owner: $o{i}, name: $r{i}) {{ pullRequest(number: $n{i}) {{ {PR_FIELDS} }} }}"));
        keys.push(format!("{o}/{r}#{n}"));
    }
    let (data, failure) = backend.graphql(batch.finish())?;
    let prs = state_nodes(&data, keys);
    if !prs.values().any(truthy) {
        return Err(failure);
    }
    Ok(json!({"ok": true, "prs": prs, "owners": backend.owners()}))
}

fn state_nodes(data: &Value, keys: Vec<String>) -> Map<String, Value> {
    keys.into_iter()
        .enumerate()
        .map(|(i, key)| {
            let node = &data[format!("p{i}")]["pullRequest"];
            (
                key,
                if node.is_object() {
                    node.clone()
                } else {
                    Value::Null
                },
            )
        })
        .collect()
}

fn text(value: &Value, key: &str) -> Result<String> {
    value
        .as_str()
        .filter(|s| (1..=256).contains(&s.chars().count()))
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} must be 1 to 256 characters"))
}

pub(super) fn search(request: &Value, backend: &impl Backend) -> Result<Value> {
    let query = text(&request["query"], "query")?;
    let limit = number(&request["limit"], LIMIT as u64)
        .ok_or_else(|| format!("limit must be 1 to {LIMIT}"))?;
    let mut variables = vec![("q".into(), json!(query)), ("n".into(), json!(limit))];
    if !request["after"].is_null() {
        variables.push(("a".into(), json!(text(&request["after"], "after")?)));
    }
    let (data, failure) = backend.graphql(Graphql {
        query: SEARCH.into(),
        variables,
    })?;
    let found = &data["search"];
    if !found.is_object() {
        return Err(failure);
    }
    let prs = found["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|node| truthy(&node["url"]))
        .collect::<Vec<_>>();
    let count = &found["issueCount"];
    let total = if truthy(count) {
        count.clone()
    } else {
        json!(prs.len())
    };
    let page = &found["pageInfo"];
    Ok(json!({
        "ok": true, "owners": backend.owners(), "total": total, "prs": prs,
        "endCursor": page["endCursor"], "hasNextPage": truthy(&page["hasNextPage"]),
    }))
}

pub(super) fn repo_numbers(request: &Value, backend: &impl Backend) -> Result<Value> {
    let org = request["org"]
        .as_str()
        .filter(|s| owner(s))
        .ok_or("invalid repository owner")?;
    let repos = list(&request["repos"], LIMIT, "repos", "repositories")?;
    let mut batch = Batch::default();
    for (i, repo) in repos.iter().enumerate() {
        let repo = repo.as_str().ok_or("invalid repository name")?;
        let (o, r) = repo.split_once('/').unwrap_or((org, repo));
        if !owner(o) || !name(r) {
            return Err("invalid repository name".into());
        }
        batch.repository(i, o, r);
        batch.fields.push(format!(
            "r{i}: repository(owner: $o{i}, name: $r{i}) {{ issues(first: 1, orderBy: {{field: CREATED_AT, direction: DESC}}) {{ nodes {{ number }} }} pullRequests(first: 1, orderBy: {{field: CREATED_AT, direction: DESC}}) {{ nodes {{ number }} }} }}"
        ));
    }
    let (data, failure) = backend.graphql(batch.finish())?;
    if !(0..repos.len()).any(|i| data[format!("r{i}")].is_object()) {
        return Err(failure);
    }
    let newest = repos
        .iter()
        .enumerate()
        .filter_map(|(i, repo)| {
            let record = &data[format!("r{i}")];
            let count = ["issues", "pullRequests"]
                .into_iter()
                .filter_map(|kind| number(&record[kind]["nodes"][0]["number"], PR_NUMBER_LIMIT))
                .max()?;
            Some((repo.as_str()?, count))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    Ok(json!({"ok": true, "newest": newest}))
}

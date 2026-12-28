mod departure;
mod gates;
mod owner_lookup;
mod page;
use super::{Error, Path, Result, Value, json};
use crate::{
    domain::{
        open_work::{self, owners},
        reviews::github::{Gh, Reply, Request, Time},
        settings::Values,
    },
    external::{
        agents,
        github::{self, Client},
        open_work::{Local, statuses},
    },
};
use owner_lookup::resolve_owners;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
const SEARCH: &str = include_str!("pulls.graphql");
fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(e.to_string())
}

pub(crate) struct Scope {
    pub queries: Vec<String>,
    pub owners: BTreeMap<String, String>,
    pub owner_error: Option<String>,
    pub clones: Vec<String>,
}
pub(crate) fn scope(cfg: &Values, status: &Path) -> Result<Scope> {
    let author = &cfg["ORCH_PR_AUTHOR"];
    if author.is_empty() {
        return Err(invalid("ORCH_PR_AUTHOR required"));
    }
    let end = Instant::now() + Duration::from_secs(45);
    let client = agents::Client::new(cfg, Some(end));
    let git = Local(end);
    let work = open_work::load(&client, &git).map_err(invalid)?;
    let found = open_work::discover(&work, &git).map_err(invalid)?;
    if !found.failed.is_empty() {
        return Err(invalid(found.failed.join(", ")));
    }
    let (owners, owner_error) = match resolve_owners(&client, &work, &git, status) {
        Ok(map) => (map, None),
        Err(e) => (BTreeMap::new(), Some(e.to_string())),
    };
    Ok(Scope {
        queries: queries(&found.found.repos, author, &cfg["ORCH_PR_SINCE"]),
        owners,
        owner_error,
        clones: found.found.clones,
    })
}
fn queries(repos: &[String], author: &str, since: &str) -> Vec<String> {
    let filter = if since.is_empty() {
        String::new()
    } else {
        format!(" updated:>={since}")
    };
    repos
        .chunks(10)
        .map(|group| {
            let names = group
                .iter()
                .map(|repo| format!("repo:{repo}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("is:pr is:open author:{author}{filter} {names}")
        })
        .collect()
}
pub(crate) fn reviewer() -> Result<Scope> {
    let scope =
        std::env::var("ORCH_WATCHERS_PR_SCOPE").map_err(|_| invalid("--scope required for prs"))?;
    let queries = [
        "review-requested:@me",
        "reviewed-by:@me -review-requested:@me",
    ]
    .map(|q| format!("is:pr is:open {q} archived:false {scope}"))
    .into();
    Ok(Scope {
        queries,
        owners: BTreeMap::new(),
        owner_error: None,
        clones: vec![],
    })
}
pub(crate) struct Poll {
    client: Client,
    end: Time,
    size: u32,
    limit: u32,
    remaining: usize,
}
impl Poll {
    pub(crate) fn new(cfg: &Values, end: Time) -> Result<Self> {
        let bound = |key: &str| cfg[key].parse::<u32>().unwrap_or(50).clamp(1, 100);
        Ok(Self {
            client: Client::new().map_err(invalid)?,
            end,
            size: bound("ORCH_AUDIT_PAGE_PRS"),
            limit: bound("ORCH_AUDIT_PAGE_NODES"),
            remaining: 32 * 1024 * 1024,
        })
    }
    fn attempt(&mut self, query: &str, vars: &Value) -> Result<Option<Value>> {
        let args = ["api", "graphql", "--input", "-"].map(str::to_owned);
        let left = self.end.left(github::now()).min(30.);
        let body = serde_json::to_vec(&json!({"query":query,"variables":vars}))?;
        let response = self.request(&args, Some(&body), github::now().after(left))?;
        let data = serde_json::from_slice::<Value>(&response.stdout);
        if response.code != 0 && !data.as_ref().is_ok_and(|p| p["errors"].is_array()) {
            return Err(invalid(response.stderr));
        }
        Ok(data.ok())
    }
    fn request(&mut self, args: &[String], input: Option<&[u8]>, deadline: Time) -> Result<Reply> {
        let reply = self
            .client
            .invoke(&Request {
                args,
                input,
                deadline,
                base: 60.,
                jitter: github::jitter(1., 5.),
                caller: "orch-watch",
            })
            .map_err(invalid)?;
        self.remaining = self
            .remaining
            .checked_sub(reply.stdout.len())
            .ok_or_else(|| invalid("PR snapshot exceeds 32 MiB"))?;
        Ok(reply)
    }

    pub(crate) fn search(&mut self, q: &str) -> Result<Vec<Value>> {
        let mut rows = vec![];
        let mut after = Value::Null;
        for _ in 0..20 {
            let page = self.call(
                SEARCH,
                &json!({"q":q,"after":after,"size":self.size,"limit":self.limit}),
            )?;
            let search = &page["search"];
            let nodes = search["nodes"]
                .as_array()
                .ok_or_else(|| invalid("missing search results"))?;
            self.add(&mut rows, nodes, q, &page["viewer"]["login"])?;
            if search["pageInfo"]["hasNextPage"] == false {
                return Ok(rows);
            }
            after = search["pageInfo"]["endCursor"].clone();
        }
        Err(invalid("search exceeded 20 pages"))
    }
    fn add(&mut self, rows: &mut Vec<Value>, nodes: &[Value], q: &str, me: &Value) -> Result<()> {
        for mut pr in nodes.iter().cloned() {
            self.expand(&mut pr)?;
            if page::included(&pr, q, me) {
                rows.push(pr);
            }
        }
        Ok(())
    }
    pub(crate) fn limit_departures(&mut self) -> Time {
        let previous = self.end;
        let now = github::now();
        self.end = now.after(self.end.left(now).min(60.));
        previous
    }
    pub(crate) fn resume(&mut self, end: Time) {
        self.end = end;
    }
    pub(crate) fn departed(&mut self, id: &str) -> Result<Value> {
        let (_, fragment) = SEARCH
            .split_once("fragment Fields")
            .ok_or_else(|| invalid("missing PR fragment"))?;
        let query = format!(
            "query($id:ID!,$limit:Int!){{node(id:$id){{...Fields}}}} fragment Fields{fragment}"
        );
        let mut row = self.call(&query, &json!({"id":id,"limit":self.limit}))?["node"].take();
        self.expand(&mut row)?;
        Ok(row)
    }
}

#[test]
fn since_filters_open_pulls_by_update_date() {
    assert_eq!(
        queries(&["acme/web".into()], "me", "2026-12-01"),
        ["is:pr is:open author:me updated:>=2026-12-01 repo:acme/web"]
    );
}

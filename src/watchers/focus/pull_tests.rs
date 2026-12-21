use super::*;
use crate::domain::{open_work::Failure, reviews::github as api};
use serde_json::json;
use std::cell::RefCell;

struct Remotes(&'static str);
impl Git for Remotes {
    fn query(&self, path: &str, args: &[&str]) -> Result<String, Failure> {
        let error = |s: &str| {
            Err(Failure {
                code: Some(128),
                detail: s.into(),
            })
        };
        if path == "gone" {
            return error("cannot change to 'gone': No such file or directory");
        }
        match args {
            ["branch", "--show-current"] => Ok(path.into()),
            ["remote", "get-url", "origin"] => Ok(format!("git@github.com:{path}.git")),
            ["remote", "get-url", "upstream"] => match self.0 {
                "missing" => error("No such remote"),
                "bad" => error("unreadable"),
                "skip" => panic!("unexpected upstream"),
                repo => Ok(format!("git@github.com:{repo}.git")),
            },
            _ => panic!("{args:?}"),
        }
    }
}
#[derive(Default)]
struct Lists {
    calls: RefCell<Vec<String>>,
    rows: BTreeMap<String, Value>,
}

impl Gh for Lists {
    fn invoke(&self, r: &Request<'_>) -> api::Result<api::Reply> {
        let repo = &r.args[3];
        assert_eq!(
            r.args.join(" "),
            format!(
                "pr list -R {repo} --state open --json headRefName,headRepositoryOwner --limit 200"
            )
        );
        self.calls.borrow_mut().push(repo.clone());
        let rows = self.rows.get(repo);
        Ok(api::Reply {
            code: u8::from(rows.is_none()),
            stdout: serde_json::to_vec(&rows)?,
            stderr: String::new(),
            limited: false,
        })
    }
}
fn pulls(origin: Value, upstream: &'static str) -> Pulls<Remotes, Lists> {
    let lists = Lists::default();
    let mut pulls = Pulls {
        git: Remotes(upstream),
        client: Some(lists),
        repos: BTreeMap::new(),
        end: github::now().after(80.),
    };
    pulls
        .client
        .as_mut()
        .unwrap()
        .rows
        .insert("acme/web".into(), origin);
    pulls
}
fn row(owner: &str) -> Value {
    json!([{"headRefName":"feature","headRepositoryOwner":{"login":owner}}])
}

#[test]
fn origin() {
    let mut check = pulls(row("Acme"), "skip");
    assert!(check.branch("feature", "acme/web"));
    assert_eq!(*check.client.unwrap().calls.borrow(), ["acme/web"]);
    let mut check = pulls(row("someone"), "missing");
    assert!(!check.branch("feature", "acme/web"));
    assert!(!check.branch("main", "ACME/Web"));
    assert_eq!(*check.client.unwrap().calls.borrow(), ["acme/web"]);
    assert!(!pulls(json!([{"headRefName":"other"}]), "missing").branch("feature", "acme/web"));
}
#[test]
fn upstream() {
    for owner in ["acme", "fork"] {
        let mut check = pulls(json!([]), "team/web");
        check
            .client
            .as_mut()
            .unwrap()
            .rows
            .insert("team/web".into(), row(owner));
        assert_eq!(check.branch("feature", "acme/web"), owner == "acme");
        assert_eq!(
            *check.client.unwrap().calls.borrow(),
            ["acme/web", "team/web"]
        );
    }
    assert!(pulls(json!([]), "bad").branch("feature", "acme/web"));
}
#[test]
fn unavailable() {
    let mut check = pulls(json!([]), "missing");
    assert!(check.branch("gone", "acme/web"));
    assert!(check.branch("feature", "gone"));
    assert!(check.client.as_ref().unwrap().calls.borrow().is_empty());
    assert!(check.branch("feature", "other/repo"));
    assert!(pulls(Value::Array(vec![json!({}); 200]), "missing").branch("feature", "acme/web"));
    assert!(!pulls(Value::Array(vec![json!({}); 199]), "missing").branch("feature", "acme/web"));
}
#[test]
fn scan_limit() {
    let mut check = pulls(json!([]), "missing");
    for i in 0..300 {
        assert!(check.branch("feature", &format!("other/{i}")));
    }
    assert_eq!(check.client.unwrap().calls.borrow().len(), 20);
    assert_eq!(check.repos.len(), 20);
}

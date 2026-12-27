use super::*;
#[test]
fn explicit_choice_excludes_auto_close() {
    assert!(parse("task [1: yes] -> https://github.com/a/b/pull/42").is_none());
    assert_eq!(
        parse("task -> github.com/a/b/pull/42").unwrap().endpoint,
        "repos/a/b/pulls/42"
    );
    assert!(parse("task -> github.com/a/b/issues/42/extra").is_none());
}

use crate::domain::reviews::github::{Reply, Result};
use std::cell::Cell;

#[derive(Default)]
struct Calls(Cell<usize>);
impl Gh for Calls {
    fn invoke(&self, _: &Request<'_>) -> Result<Reply> {
        self.0.set(self.0.get() + 1);
        Ok(Reply {
            code: 0,
            stdout: br#"{"state":"open"}"#.to_vec(),
            stderr: String::new(),
            limited: false,
        })
    }
}

#[test]
fn lookup_cap_duplicates_and_deadline() {
    let client = Calls::default();
    let links = (0..300)
        .map(|i| parse(&format!("read -> github.com/o/r/issues/{}", i / 2)).unwrap())
        .collect::<Vec<_>>();
    let id = String::new();
    let due = links.iter().map(|link| (0, &id, link)).collect::<Vec<_>>();
    let now = github::now();
    assert_eq!(probe(&client, &due, 300, now).len(), 0);
    let results = probe(&client, &due, 300, now.after(10.));
    assert_eq!(client.0.get(), 5);
    assert_eq!(results.len(), 5);
    assert_eq!(results[&links[8].url], Some("open"));
}

#[test]
fn closed_wait_reopens_and_new_closure_is_announced_once() {
    let link = parse("read -> github.com/a/b/issues/1").unwrap();
    let id = "Kit.md\0read".to_owned();
    let mut state = State::default();
    for (status, count) in [("closed", 1), ("closed", 0), ("open", 0)] {
        let mut next = State::default();
        let results = BTreeMap::from([(link.url.clone(), Some(status))]);
        let alerts = apply(
            &state,
            &mut next,
            300,
            vec![(0, &id, &link)],
            &results,
            &Value::Null,
        );
        assert_eq!(alerts.len(), count);
        state = next;
    }
    assert!(state.since.contains_key(&format!("reopen:{id}")));
    assert!(!state.since.contains_key(&format!("closed:{id}")));
}

use super::*;
use serde_json::{Value, json};
use std::{cell::RefCell, io};

struct Fake {
    agent: Option<Value>,
    calls: RefCell<Vec<String>>,
}

impl Herdr for Fake {
    fn run(&self, args: &[String]) -> Result<()> {
        panic!("{args:?}")
    }

    fn query(&self, args: &[&str]) -> Result<Value> {
        self.calls.borrow_mut().push(args.join(" "));
        match args {
            ["agent", "get", "pane"] => self.agent.clone().ok_or(Error::Invalid("offline")),
            ["pane", "close", "pane"] => Ok(json!({})),
            _ => panic!("{args:?}"),
        }
    }
}

#[test]
fn timed_out_launch_closes_only_when_herdr_confirms_no_agent() {
    for (agent, should_close) in [
        (Some(json!({})), true),
        (Some(json!({"agent": {"pane_id": "pane"}})), false),
        (None, false),
    ] {
        let client = Fake {
            agent,
            calls: RefCell::default(),
        };
        let error = launch_error(
            &client,
            "pane",
            &io::Error::from(io::ErrorKind::TimedOut).into(),
        );
        assert!(error.to_string().contains("cannot start Claude in pane"));
        let mut expected = vec!["agent get pane"];
        expected.extend(should_close.then_some("pane close pane"));
        assert_eq!(*client.calls.borrow(), expected);
    }
}

#[test]
fn definite_launch_failure_closes_the_pane_without_a_lookup() {
    let client = Fake {
        agent: Some(json!({"agent": {"pane_id": "pane"}})),
        calls: RefCell::default(),
    };
    let error = launch_error(
        &client,
        "pane",
        &Error::Herdr {
            code: Some("invalid_request".into()),
            message: "Herdr refused the launch".into(),
        },
    );
    assert!(error.to_string().contains("Herdr refused the launch"));
    assert_eq!(*client.calls.borrow(), ["pane close pane"]);
}

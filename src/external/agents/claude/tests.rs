use super::*;
use serde_json::{Value, json};
use std::io;

struct Pane;

impl Herdr for Pane {
    fn run(&self, args: &[String]) -> Result<()> {
        panic!("{args:?}")
    }

    fn query(&self, args: &[&str]) -> Result<Value> {
        assert_eq!(args, ["pane", "close", "pane"]);
        Ok(json!({}))
    }
}

#[test]
fn timed_out_launch_closes_the_pane() {
    let error = launch_error(
        &Pane,
        "pane",
        &io::Error::from(io::ErrorKind::TimedOut).into(),
    );
    assert!(error.to_string().contains("cannot start Claude in pane"));
}

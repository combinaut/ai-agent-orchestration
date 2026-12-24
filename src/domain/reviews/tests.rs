use super::*;
use serde_json::{Value, json};
mod bindings;
mod manual;
mod providers;
mod schema;
mod verdicts;

const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const FIXTURE: &str = include_str!("../../../tests/fixtures/sweep-check/record.json");

fn script() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

struct Repo;
impl History for Repo {
    fn resolve(&self, _: &Sha) -> Result<()> {
        Ok(())
    }
    fn ancestor(&self, from: &Sha, to: &Sha) -> Result<bool> {
        Ok(from.as_str() == BASE || to.as_str() == HEAD)
    }
    fn log(&self, _: &Sha, _: &Sha) -> Result<String> {
        Ok(String::new())
    }
    fn timestamp(&self, _: &Sha) -> Result<i64> {
        Ok(10)
    }
}

struct Store<F>(F);
impl<F: Fn(&str) -> Vec<Candidate>> Transcripts for Store<F> {
    fn candidates(&self, _: &str, id: &str, _: Option<Runtime>) -> Vec<Candidate> {
        (self.0)(id)
    }
}

fn check(record: &Value, get: impl Fn(&str) -> Vec<Candidate>) -> Result<Proof> {
    let record = Record::parse(&record.to_string())?;
    record.check(
        &Request {
            head: &record.head,
            base: None,
            session: Some("worker"),
            no_transcripts: false,
            exact: false,
        },
        &Repo,
        &Store(get),
    )
}

fn manual() -> Value {
    json!({"head":HEAD,"base":BASE,"validator_ids":["v"],"findings":0,"mode":"serial"})
}
fn candidate(source: Source, text: String) -> Candidate {
    Candidate {
        source,
        text: Ok(text),
        modified: 10,
    }
}

#[test]
fn stale_evidence_is_refused() {
    let text = format!("finalize-sweep validator {HEAD}\nsession: worker");
    let stale = || Candidate {
        modified: 9,
        ..candidate(Source::Conversation, text.clone())
    };
    assert_reason(check(&manual(), |_| vec![stale()]), &Error::Stale);
    assert!(
        check(&manual(), |_| vec![
            stale(),
            candidate(Source::Conversation, text.clone())
        ])
        .is_ok()
    );
}

#[test]
fn history() {
    let mut data = manual();
    data["base"] = json!(HEAD);
    assert_reason(Record::parse(&data.to_string()), &Error::EmptyDiff);
    data["base"] = json!("c".repeat(40));
    data["head"] = json!("d".repeat(40));
    assert_reason(check(&data, |_| vec![]), &Error::BaseAncestry);
}

#[test]
fn tree_and_group() {
    for key in ["diff", "cached", "untracked_hash"] {
        let mut data = script();
        data["tree"][key] = json!("wrong");
        assert_reason(Record::parse(&data.to_string()), &Error::DirtyTree);
    }
    let mut data = script();
    data["dropped"] = data["items"].take();
    data["items"] = json!([]);
    data["open_fix"] = json!(0);
    assert_reason(Record::parse(&data.to_string()), &Error::Group("F".into()));
}

#[test]
fn script_header_refusals() {
    for (field, value, error) in [
        ("version", json!(1.0), Error::Version),
        ("pr_text", json!(1.0), Error::PrText),
        ("pr", json!("https://github.com/é/app/pull/1"), Error::Pr),
        ("pr", json!("https://github.com/ⓐ/app/pull/1"), Error::Pr),
        (
            "pr",
            json!("https://github.com/acme/a\u{301}/pull/1"),
            Error::Pr,
        ),
        ("pr", json!("https://github.com/acme/app/pull/١"), Error::Pr),
    ] {
        let mut data = script();
        data[field] = value;
        assert_reason(Record::parse(&data.to_string()), &error);
    }
}

fn assert_reason<T>(result: Result<T>, expected: &Error) {
    let mut error = result.err().expect("expected a refusal");
    while let Error::Agent { reason, .. } = error {
        error = *reason;
    }
    assert_eq!(
        std::mem::discriminant(&error),
        std::mem::discriminant(expected),
        "{error:?} vs {expected:?}"
    );
    assert_eq!(error.to_string(), expected.to_string());
}

#[test]
fn two_slices_need_five_distinct_agents() {
    let mut data = script();
    data["slices"] = json!(2);
    data["plan"][0] =
        json!({"lines":400,"files":[{"path":"a","lines":300},{"path":"b","lines":100}]});
    data["plan"]
        .as_array_mut()
        .unwrap()
        .push(json!({"lines":0,"name":"binary","files":[{"path":"c"}]}));
    data["sweep_agents"] = json!(5);
    data["sweep_agent_ids"] = json!(["a", "b", "c", "d", "e"]);
    Record::parse(&data.to_string()).unwrap();
    data["sweep_agent_ids"][4] = json!("d");
    assert_reason(Record::parse(&data.to_string()), &Error::Agents);
}
mod manifest_parity;
mod parity;

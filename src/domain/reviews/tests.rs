use super::*;
use serde_json::{Value, json};
mod bindings;
mod providers;
mod schema;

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
    check_session(record, "worker", get)
}
fn check_session(
    record: &Value,
    session: &str,
    get: impl Fn(&str) -> Vec<Candidate>,
) -> Result<Proof> {
    let record = Record::parse(&record.to_string())?;
    record.check(
        &Request {
            head: &record.head,
            base: None,
            session: Some(session),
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
fn manual_checks_every_listed_validator() {
    let mut data = manual();
    assert_reason(check(&data, |_| vec![]), &Error::NoTranscript);
    data["validator_ids"] = json!([]);
    assert!(check(&data, |_| unreachable!()).is_ok());
    data["findings"] = json!(1);
    assert_reason(check(&data, |_| unreachable!()), &Error::NoValidator(1));
    data["validator_ids"] = json!(["bad/path"]);
    assert_reason(check(&data, |_| unreachable!()), &Error::AgentId);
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

fn manual_cases() -> [(Source, String, Option<Error>); 7] {
    let brief = format!("finalize-sweep validator {HEAD}");
    let claude = json!({"type":"user","message":{"content":[{"text":brief}]}}).to_string();
    let wrong = json!({"type":"user","message":{"content":"other"}}).to_string();
    let system = format!(
        "<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content={brief}\n</SYSTEM_MESSAGE>"
    );
    let system_row =
        |body: &str| json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":body}).to_string();
    let user = json!({"type":"USER_INPUT","content":format!("{brief}\nsession: worker")});
    [
        (Source::Claude, claude.clone(), None),
        (
            Source::Claude,
            format!("{wrong}\n{claude}"),
            Some(Error::Brief),
        ),
        (
            Source::Conversation,
            format!("{brief}\nsession: worker2"),
            Some(Error::Brief),
        ),
        (Source::Agy, system_row(&system), None),
        (
            Source::Agy,
            system_row(&system.replace("worker", "other")),
            Some(Error::Brief),
        ),
        (Source::Agy, user.to_string(), None),
        (Source::Agy, "[]".into(), Some(Error::Row)),
    ]
}

#[test]
fn manual_bindings() {
    for (source, text, reason) in manual_cases() {
        let result = check(&manual(), |_| vec![candidate(source, text.clone())]);
        if let Some(reason) = reason {
            assert_reason(result, &reason);
        } else {
            result.unwrap();
        }
    }
    codex_bindings();
}

fn codex_bindings() {
    let mut data = manual();
    for (id, ok) in [
        ("/root/finalize_sweep_validator_aaaaaaaaaaaa", true),
        ("/root/wrong", false),
    ] {
        data["validator_ids"] = json!([id]);
        let result = check(&data, |_| vec![candidate(Source::Codex, String::new())]);
        if ok {
            result.unwrap();
        } else {
            assert_reason(result, &Error::Brief);
        }
    }
}

#[test]
fn envelope_ends_at_first_close() {
    let valid = "<USER_REQUEST>\nbrief\n</USER_REQUEST>";
    for tail in ["", " \n<EXTRA>abc</EXTRA> \r\n", "\n<X></X>\n<Y_2></Y_2>"] {
        assert_eq!(agy::request(&format!("{valid}{tail}")), "brief");
    }
    for tail in [
        "later",
        "\n</USER_REQUEST>",
        "\n<TAG>open",
        "\n<bad></bad>",
        "\n</USER_REQUEST>\n<X></X>",
    ] {
        assert_eq!(agy::request(&format!("{valid}{tail}")), "");
    }
    for raw in [
        "<USER_REQUEST>\n</USER_REQUEST>\nbrief\n</USER_REQUEST>",
        "<USER_REQUEST>brief\n</USER_REQUEST>",
        "<USER_REQUEST>\nbrief",
    ] {
        assert_eq!(agy::request(raw), "");
    }
}

#[test]
fn history_and_session() {
    let mut data = manual();
    data["base"] = json!(HEAD);
    assert_reason(Record::parse(&data.to_string()), &Error::EmptyDiff);
    data["base"] = json!("c".repeat(40));
    data["head"] = json!("d".repeat(40));
    assert_reason(check(&data, |_| vec![]), &Error::BaseAncestry);
    assert_reason(
        check_session(&manual(), "bad/session", |_| vec![]),
        &Error::Session,
    );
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
    assert_reason(Record::parse(&data.to_string()), &Error::Group);
}

#[test]
fn manual_message_and_task_bindings() {
    let body = format!(
        "<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content=finalize-sweep validator {HEAD}"
    );
    for (source, suffix) in [
        ("USER", ""),
        ("SYSTEM", "\n[Message] timestamp=t sender=other"),
        ("SYSTEM", "\n</SYSTEM_MESSAGE>"),
    ] {
        let row = json!({"type":"SYSTEM_MESSAGE","source":source,"content":format!("{body}{suffix}\n</SYSTEM_MESSAGE>")});
        assert_reason(
            check(&manual(), |_| vec![candidate(Source::Agy, row.to_string())]),
            &Error::Brief,
        );
    }
    let mut data = manual();
    data["validator_ids"] = json!(["/root/finalize_sweep_validator_bbbbbbbbbbbb"]);
    assert_reason(
        check(&data, |_| vec![candidate(Source::Codex, String::new())]),
        &Error::Brief,
    );
}

#[test]
fn script_header_refusals() {
    for (field, value, error) in [
        ("version", json!(1.0), Error::Version),
        ("pr_text", json!(1.0), Error::PrText),
        ("kind", json!("partial"), Error::Kind),
        ("mode", json!("serial"), Error::Mode),
        ("deviation", json!(""), Error::Deviation),
        ("pr", json!("https://github.com/ⓐ/app/pull/1"), Error::Pr),
        ("pr", json!("https://github.com/acme/á/pull/1"), Error::Pr),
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

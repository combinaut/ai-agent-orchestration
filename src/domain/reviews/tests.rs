use super::*;
use serde_json::{Value, json};
use std::fmt::Write;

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

#[test]
fn schema_refusals() {
    let cases: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/sweep-check/refusals.json"
    ))
    .unwrap();
    Record::parse(FIXTURE).unwrap();
    for (path, bad) in cases.as_object().unwrap() {
        let mut data = script();
        *data.pointer_mut(path).unwrap() = bad.clone();
        let result = Record::parse(&data.to_string());
        let reason = match path.as_str() {
            "/head" | "/base" => Error::Sha(path[1..].into(), bad.as_str().unwrap().into()),
            "/mode" => Error::Mode,
            "/kind" => Error::Kind,
            "/deviation" => Error::Deviation,
            "/run_nonce" => Error::Nonce,
            "/model" => Error::Model,
            "/pr" => Error::Pr,
            "/pr_text" => Error::PrText,
            "/slices" | "/plan" => Error::PlanCount,
            "/sweep_agents" | "/sweep_agent_ids" => Error::Agents,
            "/validators" | "/validator_ids" | "/validator_ids/0" => Error::Validators,
            "/findings" => Error::Count,
            "/tree/head" | "/tree/status" | "/tree/untracked" => Error::DirtyTree,
            "/plan/0/files" | "/plan/0/lines" => Error::LineTotal,
            "/plan/0/name" => Error::Binary,
            "/plan/0" => Error::Oversized,
            "/verdicts/CONFIRMED_NEW" => Error::TooMany,
            "/items" => Error::FindingCount,
            "/items/0/id" | "/items/0/file" => Error::EmptyFinding,
            "/items/0/verdict" => Error::Group,
            "/open_fix" => Error::OpenFix,
            _ => {
                let Some(Error::Schema(field, detail)) = result.err() else {
                    panic!("missing schema refusal at {path}")
                };
                assert!(
                    field.starts_with(path.split('/').nth(1).unwrap()),
                    "{path}: {field} {detail}"
                );
                continue;
            }
        };
        assert_reason(result, &reason);
    }
    for key in script()
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "tool")
    {
        let mut data = script();
        data.as_object_mut().unwrap().remove(key);
        match Record::parse(&data.to_string()).err() {
            Some(Error::MissingField(field)) => assert_eq!(&field, key),
            Some(Error::Schema(_, detail)) => assert_eq!(detail, format!("missing field `{key}`")),
            other => panic!("missing {key}: {other:?}"),
        }
    }
    assert!(matches!(Record::parse("{"), Err(Error::Json(_))));
    for bad in ["[]", "null"] {
        assert_reason(Record::parse(bad), &Error::Object);
    }
}

#[test]
fn plan_and_disputes() {
    let mut data = script();
    data["items"][0]["dispute"] = json!("25/F");
    data["open_fix"] = json!(0);
    for (slice, reason) in [
        (
            json!({"lines":401,"files":[{"path":"a","lines":401}]}),
            None,
        ),
        (
            json!({"lines":0,"name":"binary","files":[{"path":"b"}]}),
            None,
        ),
        (
            json!({"lines":0,"files":[{"path":"b","lines":null}]}),
            Some(Error::Binary),
        ),
        (
            json!({"lines":2,"files":[{"path":"a","lines":1},{"path":"a","lines":1}]}),
            Some(Error::DuplicatePath("a".into())),
        ),
    ] {
        data["plan"][0] = slice;
        let result = Record::parse(&data.to_string());
        if let Some(error) = reason {
            assert_reason(result, &error);
        } else {
            result.unwrap();
        }
    }
    let mut data = script();
    data["items"][0]["dispute"] = json!("a/F");
    assert_reason(Record::parse(&data.to_string()), &Error::Dispute);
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

#[test]
fn manual_bindings() {
    let brief = format!("finalize-sweep validator {HEAD}");
    let claude = json!({"type":"user","message":{"content":[{"text":brief}]}}).to_string();
    let wrong = json!({"type":"user","message":{"content":"other"}}).to_string();
    let system = format!(
        "<SYSTEM_MESSAGE>\n[Message] timestamp=t sender=worker priority=p content={brief}\n</SYSTEM_MESSAGE>"
    );
    for (source,text,ok) in [
        (Source::Claude,claude.clone(),true),
        (Source::Claude,format!("{wrong}\n{claude}"),false),
        (Source::Conversation,format!("{brief}\nsession: worker2"),false),
        (Source::Agy,json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":system}).to_string(),true),
        (Source::Agy,json!({"type":"SYSTEM_MESSAGE","source":"SYSTEM","content":system.replace("worker","other")}).to_string(),false),
        (Source::Agy,json!({"type":"USER_INPUT","content":format!("{brief}\nsession: worker")}).to_string(),true),
        (Source::Agy,"[]".into(),false),
    ]{
        let result=check(&manual(),|_|vec![candidate(source,text.clone())]);
        if ok {result.unwrap();}else if text=="[]"{assert_reason(result,&Error::Row);}else{assert_reason(result,&Error::Brief);}
    }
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

fn exchange(id: &str) -> (String, Value) {
    let record = script();
    let f = &record["items"][0];
    let mut binding = json!({"worker_session":"worker","head":HEAD,"base":BASE,"nonce":record["run_nonce"],"pr":record["pr"]});
    if id == "v" {
        (
            format!(
                "role\nfinalize-sweep validator {HEAD}\nSweep binding: {binding}\n--- Findings ---\n[{f}]"
            ),
            json!({"verdicts":[f]}),
        )
    } else {
        binding["sweep_agents"] = json!(3);
        binding["sweep_index"] = json!(
            ["one", "two", "three"]
                .iter()
                .position(|&s| s == id)
                .unwrap()
        );
        (
            format!("role\nfinalize-sweep sweep agent {HEAD}\nSweep binding: {binding}"),
            json!({"findings":if id=="one"{json!([f])}else{json!([])}}),
        )
    }
}

fn agy_rows(brief: &str, answer: &Value) -> String {
    let user = json!({"type":"USER_INPUT","content":format!("<USER_REQUEST>\n{brief}\n</USER_REQUEST>\n<META>ok</META>")});
    let reply = json!({"type":"PLANNER_RESPONSE","tool_calls":[{"name":"finish","args":answer}]});
    format!("{user}\n{reply}")
}

fn altered(target: &str, change: impl Fn(&mut String, &mut Value)) -> Result<Proof> {
    check(&script(), |id| {
        let (mut brief, mut answer) = exchange(id);
        if id == target {
            change(&mut brief, &mut answer);
        }
        vec![candidate(Source::Agy, agy_rows(&brief, &answer))]
    })
}

#[test]
fn binding_matches_entire_run() {
    altered("v", |_, _| {}).unwrap();
    for field in ["worker", "0123456789abcdef", BASE, "acme"] {
        assert_reason(
            altered("v", |brief, _| *brief = brief.replace(field, "other")),
            &Error::Binding,
        );
    }
    for field in [HEAD, "validator"] {
        assert_reason(
            altered("v", |brief, _| *brief = brief.replace(field, "other")),
            &Error::Marker,
        );
    }
}

#[test]
fn jobs_cover_manifest_once() {
    for (from, to, reason) in [
        (
            r#""sweep_agents":3"#,
            r#""sweep_agents":4"#,
            Error::JobCount,
        ),
        (r#""sweep_index":1"#, r#""sweep_index":3"#, Error::JobIndex),
        (
            r#""sweep_index":1"#,
            r#""sweep_index":0"#,
            Error::RepeatedJob,
        ),
    ] {
        assert_reason(
            altered("two", |brief, _| *brief = brief.replace(from, to)),
            &reason,
        );
    }
    assert_reason(
        altered("two", |_, answer| {
            answer["findings"] = json!([{"file":"b","line":5,"category":"bug","summary":"extra"}]);
        }),
        &Error::SweepMismatch,
    );
    assert_reason(
        altered("one", |_, answer| answer["findings"][0]["line"] = json!(4)),
        &Error::SweepMismatch,
    );
    let mut data = script();
    for (key, value) in [
        ("validators", json!(0)),
        ("validator_ids", json!([])),
        ("findings", json!(0)),
        ("items", json!([])),
        ("verdicts", json!({})),
        ("open_fix", json!(0)),
    ] {
        data[key] = value;
    }
    assert_reason(check(&data, agy_candidate), &Error::UnexpectedFindings);
}

fn agy_candidate(id: &str) -> Vec<Candidate> {
    let (brief, answer) = exchange(if id == "w" { "v" } else { id });
    vec![candidate(Source::Agy, agy_rows(&brief, &answer))]
}

#[test]
fn decisions_match_initial_and_final_messages() {
    assert_reason(
        altered("v", |brief, _| {
            *brief = brief.replace(r#""line":1"#, r#""line":2"#);
        }),
        &Error::Description,
    );
    for (field, bad) in [("reason", "no"), ("verdict", "FALSE"), ("class", "nit")] {
        assert_reason(
            altered("v", |_, answer| answer["verdicts"][0][field] = json!(bad)),
            &Error::Decision,
        );
    }
    assert_reason(
        altered("v", |_, answer| answer["verdicts"][0]["id"] = json!("X")),
        &Error::UnknownId,
    );
    assert_reason(
        altered("v", |_, answer| answer["verdicts"] = json!([])),
        &Error::NoVerdicts,
    );
    for (id, reason) in [("F", Error::RepeatedDescription), ("G", Error::Pending)] {
        assert_reason(
            altered("v", |brief, _| {
                let mut extra = script()["items"][0].clone();
                extra["id"] = json!(id);
                brief.pop();
                write!(brief, ",{extra}]").unwrap();
            }),
            &reason,
        );
    }
}

#[test]
fn complete_validator_coverage() {
    let mut data = script();
    data["validator_ids"] = json!(["v", "w"]);
    data["validators"] = json!(2);
    assert_reason(check(&data, agy_candidate), &Error::AlreadyJudged);
    let mut data = script();
    data["items"] = json!([data["items"][0], data["items"][0]]);
    data["findings"] = json!(2);
    data["verdicts"]["CONFIRMED_NEW"] = json!(2);
    data["open_fix"] = json!(2);
    assert_reason(Record::parse(&data.to_string()), &Error::DuplicateFinding);
    data["items"][1]["id"] = json!("G");
    data["items"][1]["line"] = json!(8);
    assert_reason(check(&data, agy_candidate), &Error::Unjudged);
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
fn prompt_and_answer_selection() {
    let (brief, answer) = exchange("v");
    let prompt = json!({"role":"user","content":brief});
    let claude = json!({"type":"user","sessionId":"v","message":prompt});
    let tool = json!({"type":"assistant","sessionId":"v","message":{"role":"assistant","content":[{"type":"tool_use","name":"StructuredOutput","input":answer}]}});
    let user =
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":brief}});
    let reply = json!({"type":"response_item","payload":{"type":"message","role":"assistant","phase":"final_answer","content":answer.to_string()}});
    let agy = agy_rows(&brief, &answer);
    let early = json!({"type":"USER_INPUT","content":"other"});
    for (source, rows, reason) in [
        (
            Source::Claude,
            format!("{claude}\n{tool}").replace(r#""sessionId":"v""#, r#""sessionId":"wrong""#),
            Error::WrongSession,
        ),
        (
            Source::Claude,
            format!("{claude}\n{tool}").replace("StructuredOutput", "other"),
            Error::Answer,
        ),
        (
            Source::Claude,
            format!(
                "{}\n{claude}\n{tool}",
                claude.to_string().replace("validator", "other")
            ),
            Error::Marker,
        ),
        (
            Source::Codex,
            format!(
                "{}\n{user}\n{reply}",
                user.to_string().replace("validator", "other")
            ),
            Error::Marker,
        ),
        (
            Source::Codex,
            format!("{user}\n{reply}").replace("final_answer", "commentary"),
            Error::Answer,
        ),
        (
            Source::Codex,
            format!(
                "{user}\n{reply}\n{}",
                json!({"type":"response_item","payload":null})
            ),
            Error::Row,
        ),
        (
            Source::Codex,
            format!(
                "{user}\n{reply}\n{}",
                json!({"type":"response_item","payload":[]})
            ),
            Error::Row,
        ),
        (Source::Agy, format!("{early}\n{agy}"), Error::Marker),
        (Source::Agy, agy.replace("finish", "other"), Error::Answer),
    ] {
        assert_reason(
            check(&script(), |id| {
                if id == "v" {
                    vec![candidate(source, rows.clone())]
                } else {
                    agy_candidate(id)
                }
            }),
            &reason,
        );
    }
    let mixed = json!({"type":"user","message":{"content":[{"text":5},{"text":format!("finalize-sweep validator {HEAD}")}]}});
    assert_reason(
        check(&manual(), |_| {
            vec![candidate(Source::Claude, mixed.to_string())]
        }),
        &Error::Row,
    );
}

#[test]
fn standalone_providers() {
    for (name, source) in [("claude", Source::Claude), ("codex", Source::Codex)] {
        let mut data = script();
        data["runtime"] = json!(name);
        check(&data, |id| {
            let (brief, answer) = exchange(id);
            let user = json!({"type":"message","role":"user","content":brief});
            let rows = if name == "claude" {
                let block=json!({"type":"tool_use","name":"StructuredOutput","input":answer});
                vec![
                    json!({"type":"user","sessionId":id,"message":user}),
                    json!({"type":"assistant","sessionId":id,"message":{"role":"assistant","content":[block]}}),
                ]
            } else {
                let setup = json!({
                    "type":"message","role":"user",
                    "internal_chat_message_metadata_passthrough":{"content_item_kinds":["agents_md.instructions"]}
                });
                let reply=json!({"type":"message","role":"assistant","phase":"final_answer","content":answer.to_string()});
                [setup,user,reply].map(|payload|json!({"type":"response_item","payload":payload})).to_vec()
            };
            let text=rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
            vec![candidate(source,text)]
        }).unwrap();
    }
}

#[test]
fn script_header_refusals() {
    for (field, value, error) in [
        ("version", json!(1.0), Error::Version),
        ("pr_text", json!(1.0), Error::PrText),
        ("kind", json!("partial"), Error::Kind),
        ("mode", json!("serial"), Error::Mode),
        ("deviation", json!(""), Error::Deviation),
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

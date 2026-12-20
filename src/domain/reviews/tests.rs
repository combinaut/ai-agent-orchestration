use super::*;
use serde_json::{Value, json};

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
        assert!(Record::parse(&data.to_string()).is_err(), "{path}");
    }
    for key in script()
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "tool")
    {
        let mut data = script();
        data.as_object_mut().unwrap().remove(key);
        assert!(Record::parse(&data.to_string()).is_err(), "{key}");
    }
    for bad in ["{", "[]", "null"] {
        assert!(Record::parse(bad).is_err());
    }
}

#[test]
fn plan_and_disputes() {
    let mut data = script();
    data["items"][0]["dispute"] = json!("25/F");
    data["open_fix"] = json!(0);
    for (slice, ok) in [
        (
            json!({"lines":401,"files":[{"path":"a","lines":401}]}),
            true,
        ),
        (
            json!({"lines":0,"name":"binary","files":[{"path":"b"}]}),
            true,
        ),
        (
            json!({"lines":0,"files":[{"path":"b","lines":null}]}),
            false,
        ),
        (
            json!({"lines":2,"files":[{"path":"a","lines":1},{"path":"a","lines":1}]}),
            false,
        ),
    ] {
        data["plan"][0] = slice;
        assert_eq!(Record::parse(&data.to_string()).is_ok(), ok);
    }
    let mut data = script();
    data["items"][0]["dispute"] = json!("a/F");
    assert!(Record::parse(&data.to_string()).is_err());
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
    assert!(check(&data, |_| vec![]).is_err());
    data["validator_ids"] = json!([]);
    assert!(check(&data, |_| unreachable!()).is_ok());
    data["findings"] = json!(1);
    assert!(check(&data, |_| unreachable!()).is_err());
    data["validator_ids"] = json!(["bad/path"]);
    assert!(check(&data, |_| unreachable!()).is_err());
}

#[test]
fn stale_evidence_is_refused() {
    let text = format!("finalize-sweep validator {HEAD}\nsession: worker");
    let stale = || Candidate {
        modified: 9,
        ..candidate(Source::Conversation, text.clone())
    };
    assert!(check(&manual(), |_| vec![stale()]).is_err());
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
    ]{assert_eq!(check(&manual(),|_|vec![candidate(source,text.clone())]).is_ok(),ok,"{text}");}
    let mut data = manual();
    for (id, ok) in [
        ("/root/finalize_sweep_validator_aaaaaaaaaaaa", true),
        ("/root/wrong", false),
    ] {
        data["validator_ids"] = json!([id]);
        assert_eq!(
            check(&data, |_| vec![candidate(Source::Codex, String::new())]).is_ok(),
            ok
        );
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

fn altered(target: &str, change: impl Fn(&mut String, &mut Value)) -> bool {
    check(&script(), |id| {
        let (mut brief, mut answer) = exchange(id);
        if id == target {
            change(&mut brief, &mut answer);
        }
        vec![candidate(Source::Agy, agy_rows(&brief, &answer))]
    })
    .is_ok()
}

#[test]
fn binding_matches_entire_run() {
    assert!(altered("v", |_, _| {}));
    for field in [
        "worker",
        "0123456789abcdef",
        HEAD,
        BASE,
        "acme",
        "validator",
    ] {
        assert!(
            !altered("v", |brief, _| *brief = brief.replace(field, "other")),
            "{field}"
        );
    }
}

#[test]
fn jobs_cover_manifest_once() {
    assert!(!altered("two", |brief, _| *brief = exchange("one").0));
    assert!(!altered("one", |_, answer| answer["findings"] = json!([])));
    assert!(!altered("one", |_, answer| answer["findings"][0]["line"] = json!(4)));
}

#[test]
fn decisions_match_initial_and_final_messages() {
    assert!(!altered("v", |brief, _| *brief =
        brief.replace("\"line\":1", "\"line\":2")));
    for (field, bad) in [
        ("reason", "no"),
        ("verdict", "FALSE"),
        ("class", "nit"),
        ("id", "X"),
    ] {
        assert!(!altered("v", |_, answer| answer["verdicts"][0][field] = json!(bad)));
    }
    assert!(!altered("v", |_, answer| answer["verdicts"] = json!([])));
}

#[test]
fn standalone_providers() {
    for (name, source) in [("claude", Source::Claude), ("codex", Source::Codex)] {
        let mut data = script();
        data["runtime"] = json!(name);
        check(&data,|id|{
            let (brief,answer)=exchange(id);
            let user=json!({"type":"message","role":"user","content":brief});
            let rows=if name=="claude"{
                vec![json!({"type":"user","sessionId":id,"message":user}),json!({"type":"assistant","sessionId":id,"message":{"role":"assistant","content":[{"type":"tool_use","name":"StructuredOutput","input":answer}]}})]
            }else{
                vec![json!({"type":"response_item","payload":{"type":"message","role":"user","internal_chat_message_metadata_passthrough":{"content_item_kinds":["agents_md.instructions"]}}}),json!({"type":"response_item","payload":user}),json!({"type":"response_item","payload":{"type":"message","role":"assistant","phase":"final_answer","content":answer.to_string()}})]
            };
            vec![candidate(source,rows.iter().map(Value::to_string).collect::<Vec<_>>().join("\n"))]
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

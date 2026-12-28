use super::*;
use crate::domain::reviews::gate::{
    evidence::{MARKER, comment as parse},
    post::TRAILER,
};
use serde_json::{Value, json};

fn record() -> Value {
    let mut data: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    data["runtime"] = json!("codex");
    data
}
fn entry(r: &Value) -> Value {
    json!({"user":{"login":"me"},"author_association":"OWNER","body":comment::body(r, true).unwrap()})
}
#[test]
fn features_limits_and_binary_slices() {
    let files = [
        ("lib/beta.rs", 300),
        ("lib/gamma.rs", 300),
        ("lib/big.rs", 350),
        ("tests/big.bats", 100),
        ("lib/huge.rs", 450),
        ("docs/help.md", 5),
        ("lib/blob.bin", 0),
        ("docs/pic.bin", 0),
    ]
    .map(|(path, n)| Change {
        path: path.into(),
        status: 'A',
        old: None,
        lines: (n != 0).then_some(n),
    });
    let slices = plan(files.into()).unwrap();
    let which = |path: &str| {
        slices
            .iter()
            .position(|s| s.files.iter().any(|f| f.path == path))
            .unwrap()
    };
    assert_ne!(which("lib/beta.rs"), which("docs/help.md"));
    assert_ne!(which("lib/beta.rs"), which("lib/gamma.rs"));
    assert_ne!(which("lib/big.rs"), which("tests/big.bats"));
    assert_eq!(which("lib/blob.bin"), which("docs/pic.bin"));
    assert_eq!(slices[which("docs/pic.bin")].name, "binary");
    for slice in slices {
        assert!(slice.lines <= 400 || slice.files.len() == 1);
        assert_eq!(slice.lines, total(&slice.files));
    }
}
#[test]
fn prompts_apply_search_and_context_rules() {
    for big in [true, false] {
        let jobs = prompt_jobs(big);
        assert!(
            jobs.iter()
                .all(|j| j.prompt.contains("Big repo search") == big
                    && j.prompt.contains("Does this case really happen?")
                    && j.prompt.contains("Block on unreadable code"))
        );
        assert!(jobs[0].prompt.contains("No plan or ticket excuses"));
        assert!(jobs[0].prompt.contains("This skips the footprint"));
        assert!(!jobs[2].prompt.contains("Do not read any PR"));
        assert!(
            jobs[2].prompt.contains("**Report only.**") && jobs[2].prompt.contains("**Evidence.**")
        );
        assert!(jobs[3].prompt.contains(
            include_str!("../../../../skills/review-prs/references/finding-classes.txt").trim()
        ));
    }
}

#[test]
fn hidden_and_visible_records_round_trip() {
    let mut data = record();
    data["items"][0]["summary"] = json!("a --> b");
    data["items"][0]["reason"] = json!("validator reason");
    let text = comment::body(&data, true).unwrap();
    assert!(text.starts_with(MARKER) && text.contains(data["head"].as_str().unwrap()));
    assert!(text.trim_end().ends_with(TRAILER));
    assert!(text.contains("**Kept**") && !text.contains("<details>"));
    let legacy = format!("{MARKER}\n\x60\x60\x60json\n{data}\n\x60\x60\x60");
    for body in [text, legacy] {
        assert_eq!(parse(&body).unwrap(), data);
        let context = discussion::context(
            &Value::Null,
            &[json!({"body":body,"author_association":"MEMBER"})],
            &[],
            &[],
        );
        assert!(context.contains("reason: validator reason"));
    }
    data["dropped"] = json!([{"id":"D","summary":"dropped"}]);
    let text = comment::body(&data, true).unwrap();
    assert!(text.find("**Kept**").unwrap() < text.find("<details><summary>Dropped (1)").unwrap());
    assert!(text.contains("</details>"));
    data["pad"] = json!("x".repeat(4 * 1024 * 1024));
    assert!(comment::body(&data, true).unwrap_err().contains("4194304"));
}
#[test]
fn history_and_ordinary_comments_have_separate_windows() {
    let mut data = record();
    let mut comments: Vec<_> = (0..52)
        .map(|n| {
            data["items"][0]["summary"] = json!(format!("item-{n:02}"));
            entry(&data)
        })
        .collect();
    comments.extend((0..60).map(|n| json!({"body":format!("plain-{n:02}")})));
    let mut stranger = entry(&data);
    stranger["author_association"] = json!("NONE");
    stranger["user"]["login"] = json!("stranger");
    comments.push(stranger);
    for bad in [json!("bad"), json!([{}])] {
        data["items"] = bad;
        comments.push(entry(&data));
    }
    comments.push(json!({"author_association":"OWNER","body":format!("{MARKER}\nbroken")}));
    let text = discussion::context(
        &Value::Null,
        &comments,
        &[],
        &[json!({"body":"review summary"})],
    );
    assert!(!text.contains("item-01") && !text.contains("plain-00"));
    assert!(text.find("item-02").unwrap() < text.find("item-51").unwrap());
    assert_eq!(text.matches("Comment by ").count(), 50);
    assert!(
        text.contains("Comment by stranger")
            && text.contains("broken")
            && text.contains("review summary")
    );
    assert_eq!(text.matches(MARKER).count(), 4);
}

#[test]
fn compressed_history_shares_one_budget() {
    let mut data = record();
    let comments: Vec<_> = (1..=4)
        .map(|n| {
            data["items"][0]["summary"] = json!(format!("outcome-{n}"));
            data["items"][0]["reason"] =
                json!("x".repeat(if n == 1 { 10 } else { 4 * 1024 * 1024 - 10000 }));
            entry(&data)
        })
        .collect();
    let text = discussion::context(&Value::Null, &comments, &[], &[]);
    assert!(text.contains("outcome-4") && text.contains("outcome-3"));
    assert!(!text.contains("outcome-2") && !text.contains("outcome-1") && !text.contains(MARKER));
}
fn prompt_jobs(big: bool) -> Vec<jobs::Job> {
    let brief = brief::Brief {
        binding: json!({}),
        folder: "dir",
        big,
    };
    let mut jobs = brief.sweep(
        &[Slice {
            name: "lib".into(),
            lines: 0,
            files: vec![],
        }],
        &Value::Null,
    );
    jobs.extend(
        brief
            .validators(&[json!({"id":"F"})], "review context")
            .unwrap(),
    );
    jobs
}

use super::*;
use jobs::{Answer, Brief};
use serde_json::{Value, json};
fn file(path: &str, lines: u64, status: char) -> Change {
    Change {
        path: path.into(),
        lines: Some(lines),
        status,
        old: None,
    }
}
#[test]
fn live_sources_anchor_related_tests_and_deletions() {
    let files = vec![
        file("a/x.rs", 1, 'D'),
        file("b/x.rs", 1, 'M'),
        file("c/x.rs", 1, 'M'),
        file("c/tests/x.rs", 1, 'A'),
        file("a/test_x.rs", 1, 'A'),
        file("d/y.rs", 1, 'D'),
        file("e/y.rs", 1, 'D'),
        file("e/tests/y.rs", 1, 'M'),
    ];
    assert_eq!(
        anchors(&files).unwrap(),
        [
            "b/x.rs", "b/x.rs", "c/x.rs", "c/x.rs", "b/x.rs", "d/y.rs", "e/y.rs", "e/y.rs"
        ]
    );
    assert!(Change::parse("A\0x\0", "1\t0\ty\0").is_none());
    assert_eq!(directories("x").count(), 0);
}
#[test]
fn first_fit_packs_four_hundred_lines_and_splits_large_units() {
    let files = vec![
        file("a", 300, 'A'),
        file("b", 101, 'A'),
        file("c", 100, 'M'),
        file("binary/d", 1, 'M'),
    ];
    let slices = plan(files).unwrap();
    assert_eq!(
        slices
            .iter()
            .map(|s| (s.name.as_str(), s.lines))
            .collect::<Vec<_>>(),
        [(".#1", 400), (".#2", 101), ("binary (text)", 1)]
    );
    let files = vec![file("src/x.rs", 300, 'A'), file("test/x.rs", 101, 'M')];
    assert_eq!(plan(files).unwrap().len(), 2);
    let files = vec![
        file("src/x.rs", 300, 'A'),
        file("test/x.rs", 100, 'M'),
        file("src/y.rs", 301, 'M'),
    ];
    let slices = plan(files).unwrap();
    assert_eq!(slices[0].lines, 400);
    assert_eq!(slices[0].files.len(), 2);
}
#[test]
fn each_slice_gets_both_roles_and_its_own_diff() {
    let brief = Brief {
        binding: json!({"head":"h","base":"b"}),
        folder: "tmp",
        big: true,
    };
    let slices = plan(vec![file("a/f", 1, 'M'), file("b/f", 1, 'M')]).unwrap();
    assert_eq!(brief.sweep(&slices[..1], &Value::Null).len(), 3);
    let jobs = brief.sweep(&slices, &json!({"title":"headline"}));
    assert_eq!(jobs.len(), 5);
    for (index, job) in jobs.iter().enumerate() {
        assert!(job.prompt.contains(&format!("\"sweep_index\":{index}")));
        assert!(job.prompt.contains("Big repo search"));
    }
    assert_eq!(
        jobs.iter().map(|j| j.name.as_str()).collect::<Vec<_>>(),
        [
            "sweep-comments a",
            "sweep-footprint a",
            "sweep-comments b",
            "sweep-footprint b",
            "pr-text"
        ]
    );
    check_prompts(&jobs);
}
fn check_prompts(jobs: &[jobs::Job]) {
    assert!(jobs[0].prompt.contains("tmp/slice-1.diff"));
    assert!(jobs[1].prompt.contains("tmp/slice-1.diff"));
    assert!(jobs[2].prompt.contains("tmp/slice-2.diff"));
    assert!(jobs[3].prompt.contains("tmp/slice-2.diff"));
    assert!(jobs[4].prompt.contains("headline"));
    assert!(!jobs[4].prompt.contains("**No context.**"));
    assert!(jobs[0].prompt.contains("**No context.**"));
}
#[test]
fn validators_split_findings() {
    let brief = Brief {
        binding: json!({}),
        folder: "tmp",
        big: true,
    };
    let found = (0..41)
        .map(|i| json!({"id":format!("F{i}")}))
        .collect::<Vec<_>>();
    let validators = brief.validators(&found, "discussion").unwrap();
    assert_eq!(validators.len(), 2);
    assert_eq!(validators[1].name, "validator 2");
    assert!(validators[0].prompt.contains("discussion"));
    assert_eq!(validators[0].ids[1], "F2");
}

fn finding(line: usize) -> Value {
    json!({"file":"f","line":line,"category":"bug","summary":format!("issue {line}"),"evidence":"e"})
}
fn verdict(id: &str, name: &str, class: &str) -> Value {
    json!({"id":id,"verdict":name,"class":class,"reason":"reason"})
}

#[test]
fn jobs_validate_findings() {
    let job = jobs::Job {
        name: "j".into(),
        prompt: String::new(),
        ids: vec![],
    };
    assert_eq!(job.schema()["required"], json!(["findings"]));
    let valid = json!({"findings":[finding(0)]});
    assert!(job.check("id", &valid).is_ok());
    assert!(job.check("bad/id", &valid).is_err());
    for (key, value) in [
        ("line", json!(-1)),
        ("file", json!("")),
        ("summary", json!("")),
    ] {
        let mut data = valid.clone();
        data["findings"][0][key] = value;
        assert!(job.check("id", &data).is_err());
    }
}
#[test]
fn validators_need_one_decision_per_id() {
    let job = jobs::Job {
        name: "v".into(),
        prompt: String::new(),
        ids: vec!["F".into()],
    };
    assert_eq!(job.schema()["required"], json!(["verdicts"]));
    let good = verdict("F", "FALSE", "nit");
    assert!(job.check("id", &json!({"verdicts":[good]})).is_ok());
    for invalid in [
        verdict("F", "bad", "fix"),
        verdict("F", "FALSE", "bad"),
        verdict("G", "FALSE", "nit"),
    ] {
        assert!(job.check("id", &json!({"verdicts":[invalid]})).is_err());
    }
    assert!(job.check("id", &json!({"verdicts":[good,good]})).is_err());
}

#[test]
fn report_counts_distinct_undisputed_fixes() {
    let swept = [Answer {
        id: "s".into(),
        values: vec![finding(0), finding(1), finding(0), finding(2), finding(3)],
    }];
    let found = report::distinct(&swept);
    assert_eq!(found.len(), 4);
    assert_eq!(found[3]["id"], "F4");
    let checked = [Answer {
        id: "v".into(),
        values: vec![
            verdict("F1", "CONFIRMED_NEW", "fix"),
            verdict("F2", "CONFIRMED_NEW", "nit"),
            verdict("F3", "FALSE", "fix"),
            verdict("F4", "DISPUTED_DROP", "fix"),
        ],
    }];
    let claims = discussion::Claims::from([(discussion::claim(&found[3]), "3/F".into())]);
    let mut r = json!({});
    report::finish(&mut r, &swept, &checked, found, &claims).unwrap();
    assert_eq!(r["open_fix"], 1);
    assert_eq!(r["verdicts"]["CONFIRMED_NEW"], 2);
    assert_eq!(r["dropped"][0]["id"], "F3");
    assert_eq!(r["items"][2]["dispute"], "3/F");
    assert_eq!(r["items"][0]["reason"], "reason");
    assert_eq!(r["validator_ids"], json!(["v"]));
    assert_eq!(r["sweep_agent_ids"], json!(["s"]));
}

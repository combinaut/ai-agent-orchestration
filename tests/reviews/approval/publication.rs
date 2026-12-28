use super::*;
const TRAILER: &str = "*(Generated using Codex)*";
pub(super) fn write(d: &Value, dir: &Path) {
    let data: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    fs::write(dir.join("post"), data.to_string()).unwrap();
    if (data["event"] == "APPROVE" || data["event"].is_null())
        && let Some(reason) = d["failure"].as_str()
    {
        eprintln!("{reason}");
        std::process::exit(1);
    }
    println!("{}", json!({"node_id":"PRR","html_url":"posted"}));
}
pub(super) fn post(f: &Fixture, event: &str, data: &Value, code: i32) -> String {
    let mut child = f
        .command(&[
            "sweep",
            "post-review",
            "--pr",
            URL,
            "--head",
            HEAD,
            "--event",
            event,
            "--input",
            "-",
        ])
        .args(
            f.data["flag"]
                .as_str()
                .into_iter()
                .flat_map(|id| ["--sweep-record", id]),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.to_string().as_bytes())
        .unwrap();
    f.assert(child.wait_with_output().unwrap(), code)
}
pub(super) fn reject(f: &Fixture, code: i32) {
    let text = post(f, "APPROVE", &json!({"body":"ok"}), code);
    assert!(text.contains("refused"), "{text}");
    assert!(!f.calls().contains("POST"));
}
fn sent(f: &Fixture) -> Value {
    serde_json::from_slice(&fs::read(f.root.path().join("post")).unwrap()).unwrap()
}
pub(super) fn run() {
    let mut f = Fixture::new();
    reject(&f, 3);
    let text = post(&f, "APPROVE", &json!({"body":DISPUTE}), 0);
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("WARNING:"))
            .count(),
        1
    );
    assert_eq!(
        sent(&f),
        json!({"event":"APPROVE","commit_id":HEAD,"body":format!("{DISPUTE}\n\nSent by Codex\n\n{TRAILER}"),"comments":[]})
    );
    f.data["comments"] = json!([]);
    reject(&f, 1);
    for event in ["COMMENT", "REQUEST_CHANGES"] {
        post(&f, event, &json!({"body":format!("ok\n\n{TRAILER}\n")}), 0);
        assert_eq!(sent(&f)["event"], event);
        assert_eq!(
            sent(&f)["body"],
            format!("ok\n\nSent by Codex\n\n{TRAILER}")
        );
    }
    post(&f, "COMMENT", &json!({"body":"ok","event":"APPROVE"}), 1);
    assert_eq!(f.calls(), "");
    f.data["policy"] = json!(OFF);
    f.data["agent"]["agent"] = json!("unknown");
    reject(&f, 2);
    f.data["headRefOid"] = json!(BASE);
    reject(&f, 1);
    citation();
    trust();
    retries();
    without_trailer();
}
fn without_trailer() {
    let mut f = Fixture::new();
    f.env.push(("ORCH_REVIEW_ATTRIBUTION_TRAILER", "0".into()));
    let comments = json!([{"path":"a","line":1,"side":"RIGHT","body":"inline"}]);
    assert_eq!(
        post(
            &f,
            "APPROVE",
            &json!({"body":DISPUTE,"comments":comments}),
            0
        ),
        "REVIEW APPROVE posted\nWARNING: approval has no sweep record ID. Use --sweep-record to pin the reviewed record.\n"
    );
    assert_eq!(sent(&f)["body"], DISPUTE);
    assert_eq!(sent(&f)["comments"], comments);
    let mut f = Fixture::new();
    f.env.push(("ORCH_REVIEW_ATTRIBUTION_TRAILER", "0".into()));
    f.data["policy"] = json!(OFF);
    f.data["failure"] = json!("gh: Cannot approve your own pull request (HTTP 422)");
    assert_eq!(
        post(&f, "APPROVE", &json!({"body":"ok"}), 0),
        "REVIEW COMMENT posted\n"
    );
    assert_eq!(sent(&f)["body"], "Verdict: APPROVE\n\nok");
}
fn trust() {
    let mut f = Fixture::new();
    f.data["author"]["login"] = json!("outside");
    f.env.push(("ORCH_PR_AUTHOR", "publisher".into()));
    for author in ["me", "outside"] {
        f.data["comments"] = json!([comment(7, author, &record())]);
        reject(&f, 1);
    }
}
fn retries() {
    let mut f = Fixture::new();
    f.data["policy"] = json!(OFF);
    for error in ["connection lost", "gh: unrelated (HTTP 422)"] {
        f.data["failure"] = json!(error);
        post(&f, "APPROVE", &json!({"body":"ok"}), 2);
        assert_eq!(f.calls().matches("POST").count(), 1);
    }
    f.data["failure"] = json!("gh: Cannot approve your own pull request (HTTP 422)");
    assert_eq!(
        post(&f, "APPROVE", &json!({"body":"ok"}), 0),
        "REVIEW COMMENT posted\n"
    );
    assert_eq!(f.calls().matches("POST").count(), 2);
    let data = sent(&f);
    assert_eq!(data["event"], "COMMENT");
    assert_eq!(data["commit_id"], HEAD);
    assert!(
        data["body"]
            .as_str()
            .unwrap()
            .starts_with("Verdict: APPROVE\n\n")
    );
    let record: Value =
        serde_json::from_slice(&fs::read(f.records.join("reviews/PRR.json")).unwrap()).unwrap();
    assert_eq!(
        record,
        json!({"head":HEAD,"kind":"codex","session":"defender","event":"COMMENTED"})
    );
}

fn citation() {
    let mut f = Fixture::new();
    let id = "a".repeat(64);
    f.data["flag"] = json!(id);
    for body in [
        "~~~".into(),
        "<!--".into(),
        format!("Sweep record: {}", "b".repeat(64)),
        "Sweep record: bad".into(),
    ] {
        let text = post(&f, "COMMENT", &json!({"body":body}), 1);
        if matches!(body.as_str(), "~~~" | "<!--") {
            assert!(text.contains("unclosed"), "{text}");
        }
        assert!(
            text.contains("Sweep record") || text.contains("sweep record"),
            "{text}"
        );
        assert!(!f.calls().contains("POST"));
    }
    link(&mut f);
}
fn link(f: &mut Fixture) {
    let id = hash(&record());
    f.data["flag"] = json!(id);
    let body = format!("Sweep record: {URL}#issuecomment-7\n{DISPUTE}");
    post(f, "APPROVE", &json!({"body":body}), 0);
    assert_eq!(
        sent(f)["body"],
        format!("{body}\n\nSweep record: {id}\n\nSent by Codex\n\n{TRAILER}")
    );
    f.env.push(("ORCH_REVIEW_ATTRIBUTION_TRAILER", "0".into()));
    post(
        f,
        "COMMENT",
        &json!({"body":format!("Sweep record: {id}")}),
        0,
    );
    assert_eq!(sent(f)["body"], format!("Sweep record: {id}"));
}

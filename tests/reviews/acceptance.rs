use super::{
    HEAD, URL, Value,
    fixture::{BASE, DISPUTE, Fixture, OFF},
    fs, json,
};
pub(super) fn run() {
    snapshot();
    outside();
    viewer();
    identities();
    writes();
}
fn gate(f: &Fixture, ok: bool) -> String {
    let text = f.run(&["gate", "check", URL], i32::from(!ok));
    assert_eq!(f.calls().matches("pr view ").count(), 1);
    assert_eq!(text.lines().count(), 3, "{text}");
    assert_eq!(text.lines().all(|s| s.starts_with("PASS ")), ok);
    text
}
fn snapshot() {
    let mut f = Fixture::new();
    for kind in ["cursor", "pi"] {
        f.put(
            "author.json",
            &json!({"head":HEAD,"kind":kind,"session":"author"}),
        );
        f.put(
            "reviews/R.json",
            &json!({"head":HEAD,"kind":kind,"session":"reviewer","event":"APPROVED"}),
        );
        gate(&f, true);
    }
    f.save("author.json", "author");
    f.save("reviews/R.json", "reviewer");
    f.data["policy"] = json!(OFF);
    f.env.push(("ORCH_PR_AUTHOR", "@me".into()));
    assert!(gate(&f, true).contains("disabled by the live base"));
    assert!(!f.calls().contains("api user"));
    f.remove("reviews/R.json");
    assert!(gate(&f, false).contains("no independent"));
    f.save("reviews/R.json", "reviewer");
    f.put(
        "defend.json",
        &json!({"head":BASE,"kind":"codex","session":"defender"}),
    );
    assert!(gate(&f, false).contains("FAIL pr-defend"));
    f.save("defend.json", "defender");
    f.data["policy"] = json!("");
    f.data["comments"] = json!([]);
    assert!(gate(&f, false).contains("FAIL finalize sweep"));
}
fn outside() {
    let mut f = Fixture::new();
    f.env.push(("ORCH_PR_AUTHOR", String::new()));
    f.data["reviews"][0]["state"] = json!("COMMENTED");
    f.data["reviews"][0]["body"] = json!(format!("Verdict: APPROVE\n{DISPUTE}"));
    f.put(
        "reviews/R.json",
        &json!({"event":"COMMENTED","head":HEAD,"kind":"codex","session":"other"}),
    );
    gate(&f, true);
    f.remove("author.json");
    f.data["author"]["login"] = json!("outside");
    assert!(gate(&f, false).contains("no author session"));
    f.env.clear();
    gate(&f, true);
    assert!(f.calls().contains(&format!("compare/{BASE}...{HEAD}")));
    f.data["author"]["login"] = json!("me");
    assert!(gate(&f, false).contains("no author session"));
    f.data["author"] = Value::Null;
    assert!(gate(&f, false).contains("no author session"));
    f.data["author"] = json!({"login":"outside"});
    f.remove("reviews/R.json");
    assert!(gate(&f, false).contains("no independent"));
}
fn viewer() {
    let mut f = Fixture::new();
    f.remove("author.json");
    f.data["author"]["login"] = json!("outside");
    f.env.push(("ORCH_PR_AUTHOR", "@me".into()));
    gate(&f, true);
    assert_eq!(f.calls().matches("api user").count(), 1);
    f.data["viewer"] = Value::Null;
    let text = gate(&f, false);
    assert!(
        text.contains("user endpoint unavailable")
            && text.contains("not checked")
            && text.contains("PASS pr-defend"),
        "{text}"
    );
    f.data["policy"] = json!(OFF);
    for bad in [
        json!([]),
        json!({}),
        json!({"login":12}),
        json!({"login":""}),
    ] {
        f.data["viewer"] = bad;
        assert!(gate(&f, false).contains("FAIL independent review - cannot read"));
    }
    let path = f.root.path().join("settings.toml");
    fs::write(&path, "[bad").unwrap();
    f.env.push(("ORCH_CONFIG", path.display().to_string()));
    let text = gate(&f, false);
    assert!(
        text.contains("FAIL independent")
            && text.contains("PASS finalize")
            && text.contains("settings.toml"),
        "{text}"
    );
}
fn identities() {
    let mut f = Fixture::new();
    f.remove("author.json");
    defense(&f);
    let author = ["gate", "record-author", URL, "--head", HEAD];
    f.run(&["gate", "record-author", URL, "--head", BASE], 1);
    assert!(!f.records.join("author.json").exists());
    f.data["agent"] = json!({"agent":"agy","pane_id":"test"});
    f.run(&author, 0);
    let path = f.records.join("author.json");
    let first = fs::read(&path).unwrap();
    fs::write(f.root.path().join("other.db"), "activity").unwrap();
    f.env
        .push(("AGY_CONVERSATIONS_DIR", f.root.path().display().to_string()));
    f.run(&author, 0);
    assert_eq!(first, fs::read(&path).unwrap());
    f.data["agent"]["pane_id"] = json!("second");
    f.env.push(("HERDR_PANE_ID", "second".into()));
    f.run(&author, 0);
    let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(data["authors"].as_array().unwrap().len(), 2);
    for id in data["authors"].as_array().unwrap() {
        f.put(
            "reviews/R.json",
            &json!({"kind":"agy","session":id["session"],"head":HEAD,"event":"APPROVED"}),
        );
        assert!(gate(&f, false).contains("no independent"));
    }
    f.put("author.json", &json!({"authors":[null],"head":HEAD}));
    assert!(gate(&f, false).contains("invalid author"));
    assert!(f.run(&author, 1).contains("invalid author"));
}
fn writes() {
    let mut f = Fixture::new();
    f.data["write"] = json!(true);
    f.data["policy"] = json!("acceptance_gate=false");
    f.remove("reviews/R.json");
    let args = ["github", "write", "--timeout", "15", "pr", "ready", URL];
    assert!(f.run(&args, 0).contains(&format!("pr ready -- {URL}")));
    assert_eq!(f.calls().matches("pr view ").count(), 1);
    f.data["policy"] = json!(OFF);
    f.env.push(("ORCH_REVIEW_ACCEPTANCE_GATE", "0".into()));
    assert!(f.run(&args, 1).contains("no independent"));
    fs::write(
        f.root.path().join(".orchestration.toml"),
        "[review]\nacceptance_gate=false",
    )
    .unwrap();
    f.env.clear();
    assert!(f.run(&args, 1).contains("no independent"));
    assert!(!f.calls().contains("pr ready"));
    f.save("reviews/R.json", "reviewer");
    assert!(f.run(&args, 0).contains("pr ready --"));
}
fn defense(f: &Fixture) {
    f.remove("defend.json");
    f.run(&["gate", "record-defend", URL, "--head", HEAD], 0);
    assert_eq!(f.calls().lines().count(), 1);
    assert!(f.calls().starts_with("agent get"));
    let defense: Value =
        serde_json::from_slice(&fs::read(f.records.join("defend.json")).unwrap()).unwrap();
    assert_eq!(
        defense,
        json!({"session":"defender","kind":"codex","head":HEAD})
    );
}

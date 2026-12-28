use super::*;
pub(super) fn citations() {
    let mut fix = record();
    fix["items"][0]["summary"] = json!("café");
    let mut nit = fix.clone();
    nit["items"][0]["class"] = json!("nit");
    nit["open_fix"] = json!(0);
    let mut wrong_head = fix.clone();
    wrong_head["head"] = json!(BASE);
    let mut wrong_base = fix.clone();
    wrong_base["base"] = json!("c".repeat(40));
    for (name, selected, other, reason) in [
        ("fix", &fix, &nit, "undisputed: 7/F"),
        ("nit", &nit, &fix, "allows APPROVE"),
        ("dispute", &fix, &fix, "allows APPROVE"),
        ("missing", &fix, &nit, "missing"),
        ("edited", &fix, &nit, "missing"),
        ("head", &wrong_head, &nit, "another head"),
        ("base", &wrong_base, &nit, "base changed"),
        ("legacy", &fix, &nit, "allows APPROVE"),
    ] {
        check_citation(name, selected, other, reason);
    }
}

fn check_citation(name: &str, selected: &Value, other: &Value, reason: &str) {
    let mut f = Fixture::new();
    let mut body = format!("Sweep record: {}", hash(selected));
    if name == "dispute" {
        body.push('\n');
        body.push_str(DISPUTE);
    }
    if name == "legacy" {
        body.clear();
    }
    f.data["reviews"][0]["body"] = json!(body);
    f.data["submitted"] = json!([{"user":{"login":"me"},"commit_id":HEAD,"state":"APPROVED","submitted_at":"1","body":body},{"user":{"login":"me"},"commit_id":HEAD,"state":"COMMENTED","submitted_at":"2","body":DISPUTE}]);
    let mut posted = selected.clone();
    if name == "edited" {
        posted["items"][0]["summary"] = json!("changed");
    }
    f.data["comments"] = json!([comment(7, "me", &posted), comment(8, "me", other)]);
    if name == "missing" {
        f.data["comments"] = json!([comment(8, "me", other)]);
    }
    let code = i32::from(reason != "allows APPROVE");
    if matches!(name, "fix" | "nit") {
        f.data["comments"].as_array_mut().unwrap().reverse();
        publication::post(&f, "APPROVE", &json!({"body":body}), code * 3);
        f.data["comments"].as_array_mut().unwrap().reverse();
    }
    let text = gate(&f, code);
    assert!(text.contains(reason), "{name} {text}");
    let acceptance = f.run(&["gate", "check", URL], code);
    assert_eq!(
        acceptance.contains("PASS finalize sweep"),
        code == 0,
        "{name} {acceptance}"
    );
}

use super::{Check, Value, Values, command, json, settings};
use regex::Regex;
use settings::Kind;
fn safe(values: &Values) -> Option<Value> {
    let numeric = Regex::new(r"^-?[0-9]{1,8}(?:\.[0-9]{1,4})?$").ok()?;
    let mut result = json!({});
    for s in settings::settings().filter(|s| s.global()) {
        let value = values.get(s.env).map_or("", String::as_str);
        let choices = match s.kind {
            Kind::Providers => settings::PROVIDERS,
            Kind::Tiers => settings::TIERS,
            Kind::Blocks => settings::BLOCKS,
            Kind::Effort => &["low", "medium", "high", "xhigh", "max"],
            _ => &[][..],
        };
        let known = value.split(',').all(|v| choices.contains(&v));
        let number = matches!(s.kind, Kind::Integer | Kind::Number | Kind::Boolean)
            && numeric.is_match(value);
        let text = if value.is_empty() {
            "unset"
        } else if number || known {
            value
        } else {
            "configured"
        };
        result[s.key] = Value::from(text);
    }
    Some(result)
}
fn private(values: &Values, safe: &Value) -> Option<Regex> {
    let mut terms = settings::settings()
        .filter(|s| safe[s.key] == "configured")
        .filter_map(|s| values.get(s.env))
        .filter(|s| !matches!(s.as_str(), "herdr" | "codex" | "claude" | "agy"))
        .map(|s| regex::escape(s))
        .collect::<Vec<_>>();
    terms.sort_by_key(|s| std::cmp::Reverse(s.len()));
    terms.push(r#"\b(?:sk-[\w-]+|gh[pousr]_[\w-]+|github_pat_[\w-]+|xox[baprs]-[\w-]+|AIza[\w-]{20,})\b|\b[a-z][a-z0-9+.-]*://[^\s'"<>]+|[\w.+-]+@[\w.-]+(?:\.[\w-]+|:\S+)|"(?:~?/|[a-z]:\\)(?:\\.|[^"\\\n])*"|'(?:~?/|[a-z]:\\)[^'\n]+'|(?:~?/|[a-z]:\\)[^\s'"><,()]+"#.into());
    Regex::new(&format!("(?i){}", terms.join("|"))).ok()
}
fn hint(check: &Check) -> String {
    if check.result.ok {
        return String::new();
    }
    let Some((exe, rest)) = check.result.command.split_first() else {
        return check.hint.clone();
    };
    let base = exe.rsplit('/').next().unwrap_or_default();
    if !matches!(base, "brew" | "npm" | "herdr" | "codex" | "claude" | "agy") {
        return check.hint.clone();
    }
    let mut args = vec![base.to_owned()];
    args.extend_from_slice(rest);
    command(&args)
}
pub(crate) fn payload(values: &Values, checks: &[Check]) -> Option<Vec<u8>> {
    let safe = safe(values)?;
    let re = private(values, &safe)?;
    let redact = |s: &str| re.replace_all(s, "<redacted>").into_owned();
    let rows: Vec<_> = checks
        .iter()
        .map(|c| {
            let text = &c.result.message;
            let message = if c.name == "Install" && text.starts_with("This copy is on branch ") {
                "This copy is on branch <redacted>, not main, so it cannot be updated here.".into()
            } else if c.name == "Install" && text.starts_with("Could not check for updates:") {
                "Could not check for updates: <redacted>".into()
            } else {
                redact(text)
            };
            let hint = hint(c);
            let hint = if hint.starts_with("npm install -g @") {
                hint
            } else {
                redact(&hint)
            };
            json!({"name":redact(&c.name),"ok":c.result.ok,"message":message,"hint":hint})
        })
        .collect();
    serde_json::to_vec(&json!({"checks":rows,"settings":safe})).ok()
}

#[test]
fn private_diagnostics_are_never_sent() {
    let values = Values::from([("ORCH_PR_AUTHOR", "hidden-author".into())]);
    let checks = [
        "Inspect git worktree prune --dry-run in \"/private/clone with spaces\" (1 prunable).",
        "Fetch failed with ghp_private or hidden-author",
        "This copy is on branch secret-branch, not main, so it cannot be updated here.",
    ]
    .map(|text| Check {
        name: "Install".into(),
        hint: String::new(),
        result: super::Finding::bad(text),
    });
    let text = String::from_utf8(payload(&values, &checks).unwrap()).unwrap();
    for private in [
        "secret-branch",
        "ghp_private",
        "hidden-author",
        "clone with spaces",
    ] {
        assert!(!text.contains(private));
    }
}

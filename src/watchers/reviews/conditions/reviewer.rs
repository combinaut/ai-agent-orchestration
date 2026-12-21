use super::{Facts, Result, Value, field, invalid};
fn changes(out: &mut Facts, reviews: &[Value], pr: &Value, label: &str) {
    let changes = reviews
        .iter()
        .filter(|r| r["state"] == "CHANGES_REQUESTED")
        .map(|r| field(r, "id"))
        .collect::<Vec<_>>();
    if !changes.is_empty() || pr["reviewDecision"] == "CHANGES_REQUESTED" {
        out.push((
            format!("changes:{}", changes.join(",")),
            format!("{label}: CHANGES_REQUESTED"),
        ));
    }
}
pub(super) fn reviewer(
    pr: &Value,
    head: &str,
    rollup: &Value,
    reviews: &[Value],
    threads: &[String],
) -> Result<Facts> {
    let label = format!("{} ({})", field(pr, "title"), field(pr, "url"));
    let state = field(pr, "state");
    let ci = field(rollup, "state");
    if state == "OPEN"
        && !matches!(
            ci.as_str(),
            "FAILURE" | "ERROR" | "SUCCESS" | "EXPECTED" | "PENDING"
        )
    {
        return Err(invalid());
    }
    let mut out = threads
        .iter()
        .map(|id| {
            (
                format!("thread:{id}"),
                format!("{label}: unresolved thread {id}"),
            )
        })
        .collect::<Facts>();
    changes(&mut out, reviews, pr, &label);
    if matches!(ci.as_str(), "FAILURE" | "ERROR") {
        out.push((
            format!("red:{head}"),
            format!(
                "{label}: red checks on {}",
                head.chars().take(9).collect::<String>()
            ),
        ));
    }
    if state != "OPEN" {
        out.push((state.clone(), format!("{label}: {state}")));
    }
    Ok(out)
}

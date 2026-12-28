use super::{LIMIT, Stage, invocation::shell, printed};
use crate::domain::guard::{base, patterns};
pub(super) fn files(s: &Stage) -> &[String] {
    let mut args = &s.args[1..];
    while let Some((a, rest)) = args
        .split_first()
        .filter(|(a, _)| a.starts_with('-') && *a != "-")
    {
        args = rest;
        if a == "--" {
            break;
        }
    }
    args
}
pub(super) fn output(s: &Stage) -> Option<Vec<String>> {
    s.doc
        .as_ref()
        .map(|doc| vec![doc.body.clone()])
        .or_else(|| printed(s))
}
pub(super) fn targets(s: &Stage) -> Vec<(&String, bool)> {
    let mut targets: Vec<_> = s
        .redirects
        .iter()
        .filter(|(op, _)| matches!(op.as_str(), ">" | ">>" | ">|" | "&>" | "&>>"))
        .map(|(op, v)| (v, op.ends_with(">>")))
        .collect();
    if s.name() == "tee" {
        let append = s.args.iter().any(|a| patterns::APPEND.is_match(a));
        targets.extend(files(s).iter().map(|a| (a, append)));
    }
    targets
}
pub(super) fn written_text(stage: &Stage, previous: Option<&Stage>) -> Option<Vec<String>> {
    output(stage).or_else(|| match stage.name() {
        "tee" | "cat" => previous.and_then(output),
        _ => None,
    })
}
pub(super) fn executable(code: &str) -> bool {
    !code.starts_with("#!")
        || code
            .lines()
            .next()
            .is_some_and(|l| l[2..].split_whitespace().any(|w| shell(base(w))))
}
pub(super) fn join(a: &[String], b: &[String]) -> Vec<String> {
    if a.is_empty() {
        return b.to_vec();
    }
    if b.is_empty() {
        return a.to_vec();
    }
    (0..a.len().max(b.len()))
        .map(|i| {
            let left = a.get(i).unwrap_or(&a[0]);
            let right = b.get(i).unwrap_or(&b[0]);
            if left.len() > LIMIT {
                return left.clone();
            }
            format!("{left}\n{right}")
        })
        .collect()
}

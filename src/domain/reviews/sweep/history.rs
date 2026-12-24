use super::jobs::VERDICTS;
use crate::domain::reviews::{findings::valid_history, gate::field};
use serde_json::Value;
use std::collections::HashSet;
const LIMIT: usize = 60_000;
#[derive(Default)]
pub(super) struct History {
    entries: Vec<(String, Vec<Value>)>,
    bytes: usize,
}
fn items(mut record: Value) -> Option<Vec<Value>> {
    let list = |v: Option<Value>| match v {
        Some(Value::Array(a)) => Some(a),
        None => Some(vec![]),
        _ => None,
    };
    let map = record.as_object_mut()?;
    let mut values = list(map.remove("items"))?;
    values.extend(list(map.remove("dropped"))?);
    values.iter().all(valid_history).then_some(values)
}
impl History {
    pub(super) fn add(&mut self, who: &str, record: Value) -> bool {
        let Some(values) = items(record) else {
            return false;
        };
        self.bytes += serde_json::to_vec(&values).map_or(0, |b| b.len());
        if self.bytes <= 8 * 1024 * 1024 && self.entries.len() < 50 {
            self.entries.push((who.to_owned(), values));
        }
        true
    }
    pub(super) fn render(&self) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        let mut seen = HashSet::new();
        let mut lines = self
            .entries
            .iter()
            .rev()
            .flat_map(|(who, values)| values.iter().map(move |v| (who, v)))
            .filter(|(_, v)| seen.insert(key(v)))
            .map(|(who, v)| line(who, v))
            .collect::<Vec<_>>();
        lines.sort_by_key(|(keep, _)| *keep);
        Some(fit(&lines))
    }
}
fn key(v: &Value) -> [&str; 7] {
    [
        "file", "line", "category", "class", "verdict", "summary", "reason",
    ]
    .map(|name| {
        if name == "line" {
            v[name].as_number().map_or("", serde_json::Number::as_str)
        } else {
            field(v, name)
        }
    })
}
fn line(who: &str, v: &Value) -> (bool, String) {
    let [file, n, category, class, verdict, summary, reason] = key(v);
    let cut = |s: &str, len| s.chars().take(len).collect::<String>();
    let text = format!(
        "- {}: {}:{n} {} {class} {verdict}: {}; reason: {}",
        cut(who, 40),
        cut(file, 200),
        cut(category, 60),
        cut(summary, 300),
        cut(reason, 500)
    );
    (VERDICTS[..3].contains(&verdict), text)
}
fn fit(lines: &[(bool, String)]) -> String {
    if lines.is_empty() {
        return "- no findings".into();
    }
    let notice = |n| {
        format!(
            "- {n} earlier sweep outcomes left out to fit {LIMIT} characters; rejections go first"
        )
    };
    let mut remaining = LIMIT - notice(lines.len()).len() - 1;
    let mut kept = vec![];
    for (_, line) in lines {
        let len = line.chars().count() + 1;
        if let Some(room) = remaining.checked_sub(len) {
            remaining = room;
            kept.push(line.clone());
        }
    }
    if kept.len() < lines.len() {
        kept.push(notice(lines.len() - kept.len()));
    }
    kept.join("\n")
}
#[test]
fn recent_history_is_bounded() {
    let mut history = History::default();
    let mut record: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    for n in 0..100 {
        record["items"][0]["line"] = serde_json::json!(n);
        assert!(history.add("reviewer", record.clone()));
    }
    let rendered = history.render().unwrap();
    assert_eq!(rendered.lines().count(), 50);
    assert!(rendered.contains("a:49 "));
    assert!(!rendered.contains("a:50 "));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rendered_history_reserves_room_for_the_omission_count() {
        let lines = vec![(false, "é".repeat(1000)); 70];
        let text = fit(&lines);
        assert_eq!(text.lines().count(), 60);
        assert!(text.ends_with(
            "11 earlier sweep outcomes left out to fit 60000 characters; rejections go first"
        ));
        assert_eq!(fit(&[]), "- no findings");
        let notice =
            "- 1 earlier sweep outcomes left out to fit 60000 characters; rejections go first";
        let line = "x".repeat(60000 - notice.len() - 2);
        assert_eq!(fit(&[(false, line.clone())]), line);
        assert_eq!(fit(&[(false, format!("{line}x"))]), notice);
    }
    #[test]
    fn history_caps_serialized_bytes_and_rejects_invalid_findings() {
        let mut history = History::default();
        assert!(history.render().is_none());
        assert!(!history.add("u", serde_json::json!({"items":[{}]})));
        history.bytes = 8 * 1024 * 1024 - 2;
        assert!(history.add("u", serde_json::json!({})));
        assert_eq!(history.entries.len(), 1);
        assert!(history.add("u", serde_json::json!({})));
        assert_eq!(history.entries.len(), 1);
    }
}

#[test]
fn rejections_precede_unique_kept_claims_and_fields_are_bounded() {
    use serde_json::json;
    let mut h = History::default();
    let mut r: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/sweep-check/record.json"
    ))
    .unwrap();
    r["items"][0]["summary"] = json!("kept claim");
    let mut other = r["items"][0].clone();
    other["verdict"] = json!("FALSE");
    other["summary"] = json!("important rejection");
    other["file"] = json!("a".repeat(61000));
    other["category"] = json!("c".repeat(61000));
    r["dropped"] = json!([other]);
    assert!(h.add("a", r.clone()));
    assert!(h.add("b", r));
    let text = h.render().unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(text.lines().next().unwrap().contains("important rejection"));
    assert!(text.lines().all(|s| s.len() < 1000));
    assert!(text.contains("kept claim"));
    let text = fit(&[
        (false, "x".repeat(LIMIT - 200)),
        (false, "L".repeat(300)),
        (false, "short".into()),
    ]);
    assert!(text.len() <= LIMIT && !text.contains("LL") && text.contains("short"));
    assert!(
        text.lines()
            .last()
            .unwrap()
            .contains("1 earlier sweep outcomes left out")
    );
}

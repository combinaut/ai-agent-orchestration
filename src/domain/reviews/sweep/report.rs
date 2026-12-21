use super::{
    discussion::{Claims, claim},
    jobs::{Answer, VERDICTS},
};
use crate::domain::reviews::gate::field;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
pub(crate) fn distinct(answers: &[Answer]) -> Vec<Value> {
    let mut seen = HashSet::new();
    answers
        .iter()
        .flat_map(|a| &a.values)
        .filter(|v| {
            seen.insert((
                field(v, "file"),
                v["line"].as_u64(),
                field(v, "category"),
                field(v, "summary"),
            ))
        })
        .enumerate()
        .map(|(i, v)| numbered(i, v))
        .collect()
}
fn numbered(i: usize, v: &Value) -> Value {
    json!({
        "id":format!("F{}",i+1),
        "file":v["file"],"line":v["line"],
        "category":v["category"],"summary":v["summary"],
        "evidence":v["evidence"]
    })
}
pub(crate) fn finish(
    record: &mut Value,
    swept: &[Answer],
    checked: &[Answer],
    found: Vec<Value>,
    claims: &Claims,
) -> Result<(), String> {
    let verdicts = checked
        .iter()
        .flat_map(|a| &a.values)
        .map(|v| (field(v, "id"), v))
        .collect::<HashMap<_, _>>();
    let mut counts = VERDICTS
        .map(|v| (v, 0usize))
        .into_iter()
        .collect::<HashMap<_, _>>();
    let mut items = vec![];
    let mut dropped = vec![];
    record["findings"] = json!(found.len());
    for mut entry in found {
        let v = verdicts.get(field(&entry, "id")).ok_or("missing verdict")?;
        let name = field(v, "verdict");
        *counts.get_mut(name).ok_or("unknown verdict")? += 1;
        merge(&mut entry, v)?;
        if !VERDICTS[..3].contains(&name) {
            dropped.push(entry);
            continue;
        }
        if entry["class"] == "fix"
            && let Some(dispute) = claims.get(&claim(&entry))
        {
            entry["dispute"] = json!(dispute);
        }
        items.push(entry);
    }
    store(record, &items, &dropped);
    record["verdicts"] = json!(counts);
    sessions(record, swept, checked);
    Ok(())
}
fn sessions(record: &mut Value, swept: &[Answer], checked: &[Answer]) {
    record["sweep_agents"] = json!(swept.len());
    record["validators"] = json!(checked.len());
    record["sweep_agent_ids"] = json!(ids(swept));
    record["validator_ids"] = json!(ids(checked));
}
fn store(record: &mut Value, items: &[Value], dropped: &[Value]) {
    record["open_fix"] = json!(
        items
            .iter()
            .filter(|i| i["class"] == "fix" && i["dispute"].is_null())
            .count()
    );
    record["items"] = json!(items);
    record["dropped"] = json!(dropped);
}
fn ids(answers: &[Answer]) -> Vec<&str> {
    answers.iter().map(|a| a.id.as_str()).collect()
}
fn merge(entry: &mut Value, v: &Value) -> Result<(), String> {
    entry
        .as_object_mut()
        .ok_or("invalid finding")?
        .remove("evidence");
    for key in ["class", "reason", "verdict"] {
        entry[key] = v[key].clone();
    }
    Ok(())
}

use crate::domain::reviews::gate::field;
use serde_json::{Value, json};
use std::collections::HashSet;

pub(crate) use super::brief::Brief;
pub(crate) const VERDICTS: [&str; 9] = [
    "CONFIRMED_NEW",
    "CONFIRMED_REGRESSED",
    "DISPUTED_DROP",
    "RESPECT_DROP",
    "ALREADY_FIXED",
    "ALLOWED_PLANNED",
    "PREEXISTING",
    "FALSE",
    "NOT_WORTH_IT",
];
pub(crate) struct Job {
    pub name: String,
    pub prompt: String,
    pub ids: Vec<String>,
}
pub(crate) struct Answer {
    pub id: String,
    pub values: Vec<Value>,
}
impl Job {
    pub(crate) fn schema(&self) -> Value {
        let string = json!({"type":"string"});
        let nonempty = json!({"type":"string","minLength":1});
        let (key, fields) = if self.ids.is_empty() {
            (
                "findings",
                json!({"file":nonempty,"category":nonempty,"line":{"type":"integer","minimum":0},"summary":nonempty,"evidence":string}),
            )
        } else {
            (
                "verdicts",
                json!({"id":string,"verdict":{"type":"string","enum":VERDICTS},"class":{"type":"string","enum":["fix","nit"]},"reason":string}),
            )
        };
        let required = fields
            .as_object()
            .into_iter()
            .flat_map(serde_json::Map::keys)
            .collect::<Vec<_>>();
        let item = json!({"type":"object","properties":fields,"required":required,"additionalProperties":false});
        json!({"type":"object","properties":{(key):{"type":"array","items":item}},"required":[key],"additionalProperties":false})
    }
    pub(crate) fn check(&self, id: &str, data: &Value) -> Result<Answer, String> {
        let values = if self.ids.is_empty() {
            let list = data["findings"]
                .as_array()
                .ok_or("findings is not a list of objects")?;
            if !list.iter().all(valid) {
                return Err("finding has an empty field or negative line".into());
            }
            list.clone()
        } else {
            self.verdicts(data)?
        };
        if !crate::domain::reviews::token(id) {
            return Err("invalid session".into());
        }
        Ok(Answer {
            id: id.into(),
            values,
        })
    }
    fn verdicts(&self, data: &Value) -> Result<Vec<Value>, String> {
        let mut todo = self.ids.iter().map(String::as_str).collect::<HashSet<_>>();
        let list = data["verdicts"].as_array().ok_or("missing verdicts")?;
        for v in list {
            let id = field(v, "id");
            if !todo.remove(id) {
                return Err(format!("unexpected or repeated verdict for {id}"));
            }
            if !VERDICTS.contains(&field(v, "verdict"))
                || !matches!(field(v, "class"), "fix" | "nit")
            {
                return Err(format!("bad verdict or class for {id}"));
            }
            if !v["reason"].is_string() {
                return Err(format!("bad reason for {id}"));
            }
        }
        if let Some(id) = self.ids.iter().find(|id| todo.contains(id.as_str())) {
            return Err(format!("no verdict for {id}"));
        }
        Ok(list.clone())
    }
}
fn valid(v: &Value) -> bool {
    v["line"].is_u64()
        && ["file", "category", "summary"]
            .iter()
            .all(|k| !field(v, k).is_empty())
}
#[test]
fn validator_fanout_is_capped_and_covers_every_finding() {
    let brief = Brief {
        binding: json!({}),
        folder: "tmp",
        big: false,
    };
    let found = (0..960)
        .map(|n| json!({"id":format!("F{n}")}))
        .collect::<Vec<_>>();
    let jobs = brief.validators(&found, "").unwrap();
    assert_eq!(jobs.len(), 12);
    assert_eq!(
        jobs.iter()
            .flat_map(|j| &j.ids)
            .collect::<HashSet<_>>()
            .len(),
        960
    );
    assert!(jobs[0].check("session", &json!({"verdicts":[]})).is_err());
}

use super::{Error, Result};
use serde_json::Value;

pub(crate) fn worker(id: &Value) -> Result<&str> {
    let owner = id["owner"].as_str().unwrap_or_default();
    if owner.is_empty()
        || !owner
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(Error::Invalid(
            "worker workspace has no valid owner token. Ask the architect to run herdr workspace report-metadata <worker-id> --source orchestrate --token owner=<architect-id>",
        ));
    }
    id["pane"].as_str().ok_or(Error::Invalid("missing pane"))
}

pub(crate) fn validate(id: &str) -> Result<&str> {
    let valid = id.strip_prefix("signal-").is_some_and(|s| {
        s.len() == 32
            && s.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    });
    if valid {
        Ok(id)
    } else {
        Err(Error::Invalid("invalid question id"))
    }
}

pub(crate) const RECORD_BYTES: u64 = 1024 * 1024;

pub(crate) fn encode(mut record: Value) -> Result<String> {
    let mut text = record.to_string();
    if text.len() as u64 <= RECORD_BYTES {
        return Ok(text);
    }
    let events = record["done_events"]
        .as_array_mut()
        .ok_or(Error::Invalid("invalid completion history"))?;
    let mut excess = text.len() as u64 - RECORD_BYTES;
    let mut discard = 0;
    for event in events.iter() {
        if excess == 0 {
            break;
        }
        excess = excess.saturating_sub(event.to_string().len() as u64 + 1);
        discard += 1;
    }
    if record["kind"] == "done" && discard == record["done_events"].as_array().map_or(0, Vec::len) {
        return Err(Error::Invalid("completion exceeds 1 MiB"));
    }
    if let Some(events) = record["done_events"].as_array_mut() {
        events.drain(..discard);
    }
    text = record.to_string();
    if text.len() as u64 > RECORD_BYTES {
        return Err(Error::Invalid("signal exceeds 1 MiB"));
    }
    Ok(text)
}

pub(crate) enum Update {
    Keep,
    Duplicate,
    Save(Value),
}

pub(crate) fn record(
    mut identity: Value,
    old: &Value,
    fields: &Value,
    new_job: bool,
    now: f64,
    job: &str,
) -> Update {
    let same = matches_worker(old, &identity);
    let reuse = same && !new_job;
    let done = fields["kind"] == "done";
    if reuse && old["kind"] == "done" {
        if !done {
            return Update::Keep;
        }
        if ["outcome", "report", "summary"]
            .iter()
            .all(|k| fields[*k] == old[*k])
        {
            return Update::Duplicate;
        }
    }
    if reuse && !done && age(old, now) < 30.0 {
        return Update::Keep;
    }
    let job = if reuse && old["kind"] != "done" {
        old["job"].as_str().unwrap_or(job)
    } else {
        job
    };
    identity["job"] = job.into();
    identity["id"] = format!("signal-{job}").into();
    identity["at"] = now.into();
    if let Some(payload) = fields.as_object() {
        for (k, v) in payload {
            identity[k] = v.clone();
        }
    }
    identity["done_events"] = events(old, same, done.then_some(&identity), now);
    Update::Save(identity)
}

fn matches_worker(old: &Value, id: &Value) -> bool {
    !old.is_null()
        && ["pane", "owner", "workspace"]
            .iter()
            .all(|k| old[*k] == id[*k])
}
fn age(value: &Value, now: f64) -> f64 {
    now - value["at"].as_f64().unwrap_or_default()
}

fn events(old: &Value, same: bool, done: Option<&Value>, now: f64) -> Value {
    let mut events: Vec<_> = old["done_events"]
        .as_array()
        .filter(|_| same)
        .into_iter()
        .flatten()
        .rev()
        .filter(|e| age(e, now) <= 3600.0)
        .take(200 - usize::from(done.is_some()))
        .cloned()
        .collect();
    events.reverse();
    events.extend(done.cloned());
    Value::Array(events)
}

pub(crate) fn line(v: &Value) -> String {
    let field = |k: &str| v[k].as_str().unwrap_or_default();
    let flat = |k: &str| field(k).split_whitespace().collect::<Vec<_>>().join(" ");
    let extra = v["recovered_from"]
        .as_str()
        .map_or_default(|s| format!(" recovered_from={s}"));
    format!(
        "WORKER QUESTION {} owner={} id={} workspace={} question={} options={}{extra}",
        field("pane"),
        field("owner"),
        field("id"),
        field("workspace"),
        flat("question"),
        flat("options")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn bounded_history() {
        let mut old = json!({"done_events":vec![json!({"at":10});205]});
        assert_eq!(
            events(&old, true, Some(&Value::Null), 20.)
                .as_array()
                .unwrap()
                .len(),
            200
        );
        old["done_events"][0]["at"] = 0.into();
        assert_eq!(events(&old, true, None, 3611.), json!([]));
        assert_eq!(events(&old, false, None, 20.), json!([]));
    }
    #[test]
    fn heartbeat_window() {
        let id = json!({"pane":"p","workspace":"w","owner":"a"});
        let fields = json!({"kind":"heartbeat"});
        let Update::Save(first) = record(id.clone(), &Value::Null, &fields, true, 0., "job") else {
            panic!()
        };
        assert!(matches!(
            record(id.clone(), &first, &fields, false, 29., "new"),
            Update::Keep
        ));
        let Update::Save(next) = record(id, &first, &fields, false, 30., "new") else {
            panic!()
        };
        assert_eq!(next["job"], "job");
    }
}

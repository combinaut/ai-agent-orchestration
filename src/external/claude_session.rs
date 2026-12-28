use serde_json::Value;

pub(super) fn process_mark(session: &Value) -> Option<&Value> {
    session
        .get("procStart")
        .filter(|mark| !mark.is_null())
        .or_else(|| session.get("startedAt").filter(|mark| !mark.is_null()))
}

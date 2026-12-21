use super::{Poll, Result, Value, github, invalid, json};

impl Poll {
    pub(crate) fn can_read(&self) -> bool {
        self.end.left(github::now()) > 2.
    }
    pub(super) fn call(&mut self, query: &str, vars: &Value) -> Result<Value> {
        for _ in 0..3 {
            if !self.can_read() {
                break;
            }
            let Some(mut page) = self.attempt(query, vars)? else {
                continue;
            };
            if let Some(message) = unresolved(&page, vars) {
                return Err(invalid(message));
            }
            if complete(&page, vars) {
                return Ok(page["data"].take());
            }
        }
        Err(invalid("incomplete GitHub page or deadline exhausted"))
    }
    pub(super) fn expand(&mut self, row: &mut Value) -> Result<()> {
        self.extend(row, "reviewThreads", "id isResolved")?;
        self.extend(row, "latestReviews", "id state author{login} commit{oid}")?;
        self.extend(row, "latestOpinionatedReviews", "id state commit{oid}")?;
        let Some(rollup) = row
            .pointer_mut("/commits/nodes/0/commit/statusCheckRollup")
            .filter(|v| !v.is_null())
        else {
            return Ok(());
        };
        self.extend(
            rollup,
            "contexts",
            "...on CheckRun{name startedAt conclusion} ...on StatusContext{context state}",
        )
    }
    fn extend(&mut self, row: &mut Value, field: &str, fields: &str) -> Result<()> {
        if row[field]["pageInfo"]["hasNextPage"] == false {
            return Ok(());
        }
        let kind = if field == "contexts" {
            "StatusCheckRollup"
        } else {
            "PullRequest"
        };
        let query = format!(
            "query($id:ID!,$cursor:String!){{node(id:$id){{... on {kind} {{page:{field}(first:100,after:$cursor){{pageInfo{{hasNextPage endCursor}} nodes{{{fields}}}}}}}}}}}"
        );
        for _ in 1..20 {
            let cursor = row[field]["pageInfo"]["endCursor"]
                .as_str()
                .ok_or_else(|| invalid("missing page cursor"))?;
            let mut page = self.call(&query, &json!({"id":row["id"],"cursor":cursor}))?;
            let next = &mut page["node"]["page"];
            let nodes = next["nodes"]
                .as_array_mut()
                .ok_or_else(|| invalid("missing page nodes"))?;
            row[field]["nodes"]
                .as_array_mut()
                .ok_or_else(|| invalid("missing initial nodes"))?
                .append(nodes);
            row[field]["pageInfo"] = next["pageInfo"].take();
            if row[field]["pageInfo"]["hasNextPage"] == false {
                return Ok(());
            }
        }
        Err(invalid(format!("{field} page limit")))
    }
}
fn unresolved<'a>(page: &'a Value, vars: &Value) -> Option<&'a str> {
    if !vars["id"].is_string() || !vars["cursor"].is_null() {
        return None;
    }
    page["errors"]
        .as_array()?
        .iter()
        .filter_map(|e| e["message"].as_str())
        .find(|s| s.contains("Could not resolve to a"))
}

fn connection(v: &Value) -> bool {
    let info = &v["pageInfo"];
    (info["hasNextPage"] == false || (info["hasNextPage"] == true && info["endCursor"].is_string()))
        && v["nodes"]
            .as_array()
            .is_some_and(|rows| rows.iter().all(Value::is_object))
}
fn valid(row: &Value) -> bool {
    let rollup = &row["commits"]["nodes"][0]["commit"]["statusCheckRollup"];
    ["id", "url", "title", "state", "headRefOid"]
        .iter()
        .all(|k| row[*k].is_string())
        && row["number"].is_u64()
        && row["repository"]["nameWithOwner"].is_string()
        && row["commits"]["nodes"][0]["commit"]
            .get("statusCheckRollup")
            .is_some()
        && (rollup.is_null() || connection(&rollup["contexts"]))
        && ["reviewThreads", "latestReviews", "latestOpinionatedReviews"]
            .iter()
            .all(|k| connection(&row[*k]))
}
fn complete(page: &Value, vars: &Value) -> bool {
    if !page["errors"].is_null() && !page["errors"].as_array().is_some_and(Vec::is_empty) {
        return false;
    }
    if vars["q"].is_null() {
        let node = &page["data"]["node"];
        return if vars["cursor"].is_string() {
            connection(&node["page"])
        } else {
            valid(node)
        };
    }
    if vars["q"].as_str().is_some_and(|q| q.contains("@me"))
        && !page["data"]["viewer"]["login"].is_string()
    {
        return false;
    }
    let search = &page["data"]["search"];
    connection(search)
        && search["nodes"]
            .as_array()
            .is_some_and(|nodes| nodes.iter().all(valid))
}
pub(super) fn included(pr: &Value, q: &str, me: &Value) -> bool {
    if !q.contains("@me") {
        return true;
    }
    let Some(login) = me.as_str() else {
        return false;
    };
    let mine = |user: &Value| {
        user["login"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(login))
    };
    if mine(&pr["author"])
        || pr["title"].as_str().is_some_and(|s| {
            s.starts_with("Automatic Update of README")
                || s.starts_with("Changes by create-pull-request")
        })
    {
        return false;
    }
    if !q.contains("reviewed-by:@me") {
        return true;
    }
    pr["latestReviews"]["nodes"]
        .as_array()
        .and_then(|reviews| reviews.iter().find(|r| mine(&r["author"])))
        .is_some_and(|r| r["commit"]["oid"].is_string() && r["commit"]["oid"] != pr["headRefOid"])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unresolved_node_is_specific_to_departures() {
        let error = "Could not resolve to a node";
        let page = json!({"errors":[{"message":"busy"},{"message":error}]});
        assert_eq!(unresolved(&page, &json!({"id":"pr"})), Some(error));
        assert_eq!(unresolved(&page, &json!({"q":"search"})), None);
        assert_eq!(unresolved(&page, &json!({"id":"pr","cursor":"next"})), None);
        assert_eq!(
            unresolved(&json!({"errors":[{"message":"busy"}]}), &json!({"id":"pr"})),
            None
        );
    }
    #[test]
    fn nested_partial_page_retries() {
        let vars = json!({"cursor":"after"});
        let mut page =
            json!({"data":{"node":{"page":{"nodes":[null],"pageInfo":{"hasNextPage":false}}}}});
        assert!(!complete(&page, &vars));
        page["data"]["node"]["page"]["nodes"] = json!([{"id":"ok"}]);
        assert!(complete(&page, &vars));
    }
    #[test]
    fn partial_nodes_and_cursor() {
        let vars = json!({"q":"repo:a/b"});
        let mut page = json!({"data":{"search":{"nodes":[],"pageInfo":{"hasNextPage":false}}}});
        assert!(complete(&page, &vars));
        page["data"]["search"]["nodes"] = json!([null]);
        assert!(!complete(&page, &vars));
        page["data"]["search"]["nodes"] = json!([]);
        page["data"]["search"]["pageInfo"]["hasNextPage"] = true.into();
        assert!(!complete(&page, &vars));
    }
}

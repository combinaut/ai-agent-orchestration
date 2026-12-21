use super::{Poll, Result, Value, github, invalid, json};

const THREADS: &str = "query($id:ID!,$cursor:String!){node(id:$id){... on PullRequest {reviewThreads(first:100,after:$cursor){pageInfo{hasNextPage endCursor} nodes{id isResolved}}}}}";

impl Poll {
    pub(super) fn call(&mut self, query: &str, vars: &Value) -> Result<Value> {
        for _ in 0..3 {
            if self.end.left(github::now()) <= 2. {
                break;
            }
            let Some(mut page) = self.attempt(query, vars)? else {
                continue;
            };
            if complete(&page, vars) {
                return Ok(page["data"].take());
            }
        }
        Err(invalid("incomplete GitHub page or deadline exhausted"))
    }
    pub(super) fn threads(&mut self, row: &mut Value) -> Result<()> {
        for _ in 1..20 {
            let info = &row["reviewThreads"]["pageInfo"];
            if info["hasNextPage"] == false {
                return Ok(());
            }
            let cursor = info["endCursor"]
                .as_str()
                .ok_or_else(|| invalid("missing thread cursor"))?;
            let mut page = self.call(THREADS, &json!({"id":row["id"],"cursor":cursor}))?;
            let next = &mut page["node"]["reviewThreads"];
            let nodes = next["nodes"]
                .as_array_mut()
                .ok_or_else(|| invalid("missing threads"))?;
            row["reviewThreads"]["nodes"]
                .as_array_mut()
                .ok_or_else(|| invalid("missing threads"))?
                .append(nodes);
            row["reviewThreads"]["pageInfo"] = next["pageInfo"].take();
        }
        if row["reviewThreads"]["pageInfo"]["hasNextPage"] == false {
            Ok(())
        } else {
            Err(invalid("thread page limit"))
        }
    }
}
fn complete(page: &Value, vars: &Value) -> bool {
    if !page["errors"].is_null() && !page["errors"].as_array().is_some_and(Vec::is_empty) {
        return false;
    }
    if vars["q"].is_null() {
        let node = &page["data"]["node"];
        return node.is_object() && node["reviewThreads"]["nodes"].is_array();
    }
    let search = &page["data"]["search"];
    let info = &search["pageInfo"];
    (info["hasNextPage"] == false || (info["hasNextPage"] == true && info["endCursor"].is_string()))
        && search["nodes"].as_array().is_some_and(|nodes| {
            nodes.iter().all(|n| {
                n["id"].is_string()
                    && n["reviewThreads"]["nodes"].is_array()
                    && n["latestReviews"]["nodes"].is_array()
            })
        })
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

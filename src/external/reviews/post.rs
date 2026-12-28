use super::{Read, approval::Decision, records};
use crate::{
    domain::reviews::{
        gate::{
            Identity, Pr, field,
            post::{cite, fallback, payload, sign},
        },
        github::Reply,
        token,
    },
    external::github::Client,
};
use serde_json::{Value, json};
pub(crate) type Outcome<T> = Result<T, (u8, String)>;
fn check(client: &Client, url: &str, head: &str, body: &str, cited: bool) -> Outcome<Identity> {
    let api = Read {
        client,
        deadline: None,
    };
    let failed = |e| (2, format!("APPROVE refused: cannot check the gate: {e}"));
    match api.approve(url, head, Some(body), None).map_err(failed)? {
        Decision::Refused(s) => return Err((1, format!("APPROVE refused: {s}"))),
        Decision::Reusable(_, _, s) => return Err((3, format!("APPROVE refused: {s}"))),
        Decision::Verified(_, _) if !cited => {
            eprintln!(
                "WARNING: approval has no sweep record ID. Use --sweep-record to pin the reviewed record."
            );
        }
        _ => (),
    }
    records::worker().map_err(|e| {
        let (code, text) = failed(e);
        (
            code,
            text.replace("the writing session", "the reviewer session"),
        )
    })
}
fn unknown(msg: impl std::fmt::Display) -> (u8, String) {
    (2, format!("review POST outcome unknown: {msg}"))
}
fn submit(client: &Client, pr: &Pr, data: &Value) -> Outcome<Reply> {
    let endpoint = format!("repos/{}/pulls/{}/reviews", pr.repo, pr.number);
    let args = ["api", "-X", "POST", &endpoint, "--input", "-"].map(str::to_owned);
    client
        .write(
            &args,
            240.,
            Some(
                serde_json::to_string_pretty(data)
                    .map_err(unknown)?
                    .as_bytes(),
            ),
        )
        .map_err(unknown)
}
fn save(
    pr: &Pr,
    head: &str,
    id: &Identity,
    response: &Value,
    comment: bool,
) -> crate::domain::reviews::github::Result<()> {
    let node = field(response, "node_id");
    if !token(node) {
        return Err(super::error("GitHub did not return a valid review node ID"));
    }
    let path = records::dir(pr, head)?
        .join("reviews")
        .join(format!("{node}.json"));
    records::immutable(
        &path,
        head,
        id,
        Some(if comment { "COMMENTED" } else { "APPROVED" }),
    )
}
fn sign_if_enabled(review: &mut Value, identity: Option<&Identity>) -> Outcome<()> {
    if let Some(id) = identity
        && super::attribution_trailer().map_err(unknown)?
    {
        sign(review, &id.kind);
    }
    Ok(())
}
pub(crate) fn run(
    url: &str,
    head: &str,
    event: &str,
    id: Option<&str>,
    input: &[u8],
) -> Outcome<String> {
    let pr = Pr::parse(url)
        .map_err(|_| (1, format!("--pr '{url}' is not a GitHub pull request URL")))?;
    let data = serde_json::from_slice(input)
        .map_err(|e| (1, format!("the review on stdin is not JSON: {e}")))?;
    let mut review = payload(&data, head, event).ok_or_else(|| {
        (
            1,
            r#"the review on stdin is {"body": "...", "comments": [...]}"#.into(),
        )
    })?;
    let cited = cite(&mut review, id).map_err(|s| (1, s))?;
    let client = Client::new().map_err(unknown)?;
    let approve = event == "APPROVE";
    let identity = if approve {
        Some(check(&client, url, head, field(&review, "body"), cited)?)
    } else {
        records::worker().ok()
    };
    sign_if_enabled(&mut review, identity.as_ref())?;
    let mut reply = submit(&client, &pr, &review)?;
    if reply.code != 0 && approve && fallback(&reply.stderr, &reply.stdout) {
        review["event"] = json!("COMMENT");
        review["body"] = json!(format!("Verdict: APPROVE\n\n{}", field(&review, "body")));
        reply = submit(&client, &pr, &review)?;
    }
    let response = posted(&reply)?;
    let link = field(&response, "html_url");
    if approve && let Some(id) = identity {
        save(&pr, head, &id, &response, review["event"] == "COMMENT")
            .map_err(|e| (2, format!("review posted at {link}; cannot record it: {e}")))?;
    }
    Ok(format!("REVIEW {} {link}", field(&review, "event")))
}
fn posted(reply: &Reply) -> Outcome<Value> {
    if reply.code != 0 {
        return Err(unknown(reply.stderr.trim()));
    }
    serde_json::from_slice::<Value>(&reply.stdout)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| unknown("invalid response"))
}

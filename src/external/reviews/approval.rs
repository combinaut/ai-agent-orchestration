use super::{CONFIG, Read, error, policy};
use crate::{
    domain::reviews::{
        Sha,
        gate::{
            Pr,
            evidence::{Evidence, record_id},
            field, login,
        },
        github::Result,
    },
    external::git,
};
use serde_json::Value;

pub(crate) enum Decision {
    Disabled,
    Refused(String),
    Verified(u64, String),
    Reusable(u64, String, String),
}
pub(crate) fn git_text(args: &[&str]) -> Result<String> {
    let (ok, text) = git::run(args).map_err(error)?;
    if !ok {
        return Err(error(format!("git {} failed", args.join(" "))));
    }
    Ok(text)
}
pub(crate) fn checkout() -> Result<String> {
    let (ok, path) = git::run(&["rev-parse", "--show-toplevel"]).map_err(error)?;
    if !ok {
        return Err(error("run this from the repository checkout"));
    }
    Ok(path)
}
pub(crate) fn local(repo: &str, base: &str) -> Result<super::Policy> {
    Sha::parse("base", base).map_err(|_| error("the PR response has no valid base.sha"))?;
    let entry = git_text(&["ls-tree", "--name-only", base, "--", CONFIG]).or_else(|failure| {
        checkout()?;
        Err(failure)
    })?;
    let text = if entry.trim().is_empty() {
        String::new()
    } else {
        git_text(&["show", &format!("{base}:{CONFIG}")])?
    };
    policy(repo, base, &text)
}
pub(crate) fn rows(pages: &Value) -> impl Iterator<Item = &Value> {
    pages
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .flatten()
}
pub(super) fn is_approval(review: &Value) -> bool {
    review["state"] == "APPROVED"
        || review["state"] == "COMMENTED"
            && field(review, "body").lines().next() == Some("Verdict: APPROVE")
}
impl Read<'_> {
    pub(crate) fn pages(&self, endpoint: &str) -> Result<Value> {
        let data = self.json(&["api", "--paginate", "--slurp", endpoint])?;
        if !data
            .as_array()
            .is_some_and(|v| v.iter().all(Value::is_array))
        {
            return Err(error("invalid GitHub pages"));
        }
        Ok(data)
    }
    fn last_body(&self, pr: &Pr, head: &str, me: &str, review: Option<u64>) -> Result<String> {
        let data = self.pages(&format!("repos/{}/pulls/{}/reviews", pr.repo, pr.number))?;
        let last = rows(&data)
            .filter(|v| {
                login(&v["user"]) == me
                    && v["commit_id"] == head
                    && !field(v, "submitted_at").is_empty()
            })
            .filter(|v| match review {
                Some(id) => v["id"] == id,
                None => is_approval(v),
            })
            .max_by_key(|v| field(v, "submitted_at"));
        if review.is_some() && last.is_none() {
            return Err(error("the submitted approval is missing"));
        }
        Ok(last.map_or("", |v| field(v, "body")).into())
    }
    pub(crate) fn approve(
        &self,
        url: &str,
        head: &str,
        body: Option<&str>,
        review: Option<u64>,
    ) -> Result<Decision> {
        let Ok(pr) = Pr::parse(url) else {
            return Ok(Decision::Refused(format!(
                "--pr '{url}' is not a GitHub pull request URL"
            )));
        };
        if Sha::parse("head", head).is_err() {
            return Ok(Decision::Refused(format!(
                "--head '{head}' is not a full 40-character SHA"
            )));
        }
        let data = self.json(&["api", &format!("repos/{}/pulls/{}", pr.repo, pr.number)])?;
        let live = field(&data["head"], "sha");
        if live != head {
            return Ok(Decision::Refused(format!(
                "the PR head is {live}, not {head}"
            )));
        }
        let base = field(&data["base"], "sha");
        if !local(&pr.repo, base)?.finalize {
            return Ok(Decision::Disabled);
        }
        self.published(&pr, url, head, body, review, &data)
    }
    fn published(
        &self,
        pr: &Pr,
        url: &str,
        head: &str,
        body: Option<&str>,
        review: Option<u64>,
        data: &Value,
    ) -> Result<Decision> {
        let base = field(&data["base"], "sha");
        let merge = git_text(&["merge-base", base, head])?;
        let me = self.viewer()?;
        let own = self.own(Some(&me))?;
        let comments = self.pages(&format!("repos/{}/issues/{}/comments", pr.repo, pr.number))?;
        let entries =
            rows(&comments).filter_map(|v| Some((v["id"].as_u64()?, &v["user"], field(v, "body"))));
        let text = match body {
            Some(value) => value.into(),
            None => self.last_body(pr, head, &me, review)?,
        };
        let proof = Evidence::latest(entries, url, head, &login(&data["user"]), &own, &me, &text);
        let proof = match proof {
            Ok(v) => v,
            Err(s) => return Ok(Decision::Refused(s)),
        };
        if let Some(issue) = history(&proof, head, field(&data["base"], "ref"), merge.trim())? {
            return Ok(Decision::Refused(issue));
        }
        let id = record_id(&proof.data);
        Ok(match proof.fixes(&text) {
            Ok(()) => Decision::Verified(proof.id, id),
            Err(s) => Decision::Reusable(proof.id, id, s),
        })
    }
}
fn history(proof: &Evidence, head: &str, branch: &str, merge: &str) -> Result<Option<String>> {
    if let Err(reason) = proof.base(branch, merge) {
        return Ok(Some(reason));
    }
    let base = field(&proof.data, "base");
    for sha in [base, head] {
        git_text(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{sha}^{{commit}}"),
        ])?;
    }
    if !git::run(&["merge-base", "--is-ancestor", base, head])
        .map_err(error)?
        .0
    {
        return Ok(Some(format!(
            "base {base} is not an ancestor of the swept {head}"
        )));
    }
    Ok(None)
}

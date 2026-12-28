use super::{Read, Verified, error, records, snapshot};
use crate::domain::reviews::{
    gate::{approved, evidence::Evidence, field, identity, lines, login},
    github::{Error, Result},
    token,
};
use serde_json::Value;
use std::path::Path;
fn approval<'a>(api: &Read<'_>, pr: &'a Value, dir: &Path, own: Option<&str>) -> Result<&'a Value> {
    let head = field(pr, "headRefOid");
    let authors = records::authors(&dir.join("author.json"), head)?;
    if authors.is_empty() {
        let author = login(&pr["author"]);
        let name = match own {
            None if !author.is_empty() => api.own(None)?,
            s => s.unwrap_or_default().into(),
        };
        if author.is_empty() || name.is_empty() || name == author {
            return Err(error("no author session record for the head"));
        }
    }
    for review in pr["reviews"].as_array().into_iter().flatten().rev() {
        let node = field(review, "id");
        if !token(node) || review["commit"]["oid"] != head {
            continue;
        }
        let record = records::read(&dir.join("reviews").join(format!("{node}.json")))?;
        if approved(review, &record, &authors, head) {
            return Ok(review);
        }
    }
    Err(error("no independent recorded approval on this head"))
}
fn sweep(api: &Read<'_>, pr: &Value, repo: &str, review: Option<&Value>, own: &str) -> Result<()> {
    let head = field(pr, "headRefOid");
    let base = field(pr, "baseRefOid");
    let review = review.unwrap_or(&Value::Null);
    let entries = comments(pr);
    let proof = Evidence::latest(
        entries,
        field(pr, "url"),
        head,
        &login(&pr["author"]),
        own,
        &login(&review["author"]),
        field(review, "body"),
    )
    .map_err(error)?;
    let comparison = api.json(&[
        "api",
        &format!("repos/{repo}/compare/{base}...{head}?per_page=1"),
    ])?;
    proof
        .base(
            field(pr, "baseRefName"),
            field(&comparison["merge_base_commit"], "sha"),
        )
        .map_err(error)?;
    proof.fixes(field(review, "body")).map_err(error)
}
impl Read<'_> {
    pub(crate) fn gate(
        &self,
        args: &[String],
        selector: Option<&str>,
        writer: bool,
    ) -> Result<(Verified, String)> {
        let data = self.query(args)?;
        let (target, pr) = snapshot(&data, selector)?;
        let config = self.remote(&pr.repo, field(&data, "baseRefOid"))?;
        if writer && !config.required {
            return Ok((target, String::new()));
        }
        let dir = records::dir(&pr, &target.head)?;
        let own = config.finalize.then(|| self.own(None)).transpose();
        let review = match &own {
            Err(e) => Err(error(e)),
            Ok(name) => approval(self, &data, &dir, name.as_deref()),
        };
        let check = match own {
            Ok(None) => Ok(()),
            Err(_) => Err(error(
                "not checked because the configured GitHub login could not be resolved",
            )),
            Ok(Some(name)) => sweep(self, &data, &pr.repo, review.as_ref().ok().copied(), &name),
        };
        let defense = identity(&records::read(&dir.join("defend.json"))?, &target.head);
        let issues = [
            review.err().map(|e| e.to_string()),
            check.err().map(|e| e.to_string()),
            defense
                .is_none()
                .then(|| "no pr-defend record for the head".into()),
        ];
        let fail = issues.iter().any(Option::is_some);
        let output = lines(issues, &target.head, config.finalize);
        if fail {
            return Err(Error::Message(output));
        }
        Ok((target, output))
    }
}
pub(crate) fn failure(e: Error) -> Error {
    match e {
        Error::Signal(_) => e,
        Error::Message(ref s)
            if s.lines().count() == 3 && (s.starts_with("PASS ") || s.starts_with("FAIL ")) =>
        {
            e
        }
        e => error(lines(
            std::array::from_fn(|_| Some(e.to_string())),
            "",
            false,
        )),
    }
}

fn comments(pr: &Value) -> impl Iterator<Item = (u64, &Value, &str)> {
    pr["comments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let id = field(c, "url")
                .rsplit_once("#issuecomment-")?
                .1
                .parse()
                .ok()?;
            Some((id, &c["author"], field(c, "body")))
        })
}

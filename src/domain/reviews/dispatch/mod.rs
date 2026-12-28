use crate::domain::{
    agents::start::valid_name,
    reviews::{
        Sha,
        gate::Pr,
        github::{Error, Result},
    },
};
use regex::Regex;
pub(crate) struct Task<'a> {
    pub url: &'a str,
    pub number: &'a str,
    pub title: &'a str,
    pub author: &'a str,
    pub sha: &'a str,
    pub kind: &'a str,
    pub agent: &'a str,
    pub cwd: &'a str,
    pub repo: &'a str,
    pub direction: &'a str,
}
pub(crate) enum Sweep {
    Disabled,
    Published(String, String, String),
}
impl Sweep {
    fn rules(&self, sha: &str) -> String {
        let Self::Published(url, fix, record) = self else {
            return "Sweep checks are disabled by review.finalize_commands = [] on the committed base; do not run a sweep.".into();
        };
        let id = url
            .rsplit_once("#issuecomment-")
            .map_or("<sweep-comment-id>", |p| p.1);
        include_str!("reuse.txt")
            .replace("@id", id)
            .replace("@sha", sha)
            .replace("@comment", url)
            .replace("@fix", fix)
            .replace("@record", record)
    }
}
impl<'a> Task<'a> {
    pub(crate) fn parse(args: &'a [String]) -> Result<Self> {
        let bad = || Error::Message("invalid dispatch target".into());
        let [
            url,
            number,
            title,
            author,
            sha,
            kind,
            agent,
            cwd,
            repo,
            rest @ ..,
        ] = args
        else {
            return Err(bad());
        };
        let direction = rest.first().map_or("right", String::as_str);
        let task = Self {
            url,
            number,
            title,
            author,
            sha,
            kind,
            agent,
            cwd,
            repo,
            direction,
        };
        task.validate()?;
        Ok(task)
    }
    fn validate(&self) -> Result<()> {
        let bad = || Error::Message("invalid dispatch target".into());
        let pr = Pr::parse(self.url)?;
        if !pr.repo.eq_ignore_ascii_case(self.repo)
            || pr.number.to_string() != self.number
            || !valid_name(self.agent)
            || Sha::parse("head", self.sha).is_err()
        {
            return Err(bad());
        }
        if !matches!(self.kind, "review" | "re-review" | "re-request")
            || !matches!(self.direction, "right" | "left" | "up" | "down")
        {
            return Err(bad());
        }
        Ok(())
    }
    pub(crate) fn prompt(
        &self,
        remote: &str,
        sweep: &Sweep,
        extra: &str,
        repo_rules: &str,
        trailer: bool,
    ) -> Result<String> {
        let rules = sweep.rules(self.sha);
        let impact = impact_line();
        let classes = include_str!("../../../../skills/review-prs/references/finding-classes.txt");
        let placeholders = Regex::new("@[a-z_]+").map_err(|e| Error::Message(e.to_string()))?;
        Ok(placeholders
            .replace_all(
                include_str!("reviewer.txt"),
                |m: &regex::Captures<'_>| match &m[0] {
                    "@url" => self.url,
                    "@title" => self.title,
                    "@author" => self.author,
                    "@sha" => self.sha,
                    "@kind" => self.kind,
                    "@kind_rules" if self.kind == "re-request" => RECHECK_RULE,
                    "@review_extra_steps" => extra,
                    "@remote" => remote,
                    "@sweep_rules" => &rules,
                    "@impact" => impact,
                    "@finding_classes" => classes,
                    "@repo_rules" => repo_rules,
                    "@agent" => self.agent,
                    "@trailer_rule" if trailer => TRAILER_CLAUSE,
                    _ => "",
                },
            )
            .into_owned())
    }
}
fn impact_line() -> &'static str {
    include_str!("../../../../skills/finalize-sweep/SKILL.md")
        .lines()
        .find(|l| l.starts_with("- **Impact.**"))
        .unwrap_or_default()
}
const RECHECK_RULE: &str =
    "Re-check every earlier finding and the author's replies against this unchanged head.";
const TRAILER_CLAUSE: &str =
    ", and end the body and every inline comment with *(Generated using Codex)* on its own line";
pub(crate) fn fork(owner: &str, repo: &str, branch: &str) -> bool {
    owner
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        && !matches!(repo, "" | "." | "..")
        && repo
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !branch.starts_with('-')
        && !branch.is_empty()
}
#[test]
fn fork_target() {
    assert!(fork("alex", ".repo", "feature/name"));
    assert!(!fork("alex", "..", "feature"));
    assert!(!fork("alex", "repo", "--all"));
}

#[cfg(test)]
mod tests;

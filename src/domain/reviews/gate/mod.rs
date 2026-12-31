pub(crate) mod disputes;
pub(crate) mod evidence;
pub(crate) mod post;
use super::github::{Error, Result};
use super::{record::PullRequest, token};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Pr {
    pub repo: String,
    pub number: u64,
}
impl Pr {
    pub(crate) fn parse(url: &str) -> Result<Self> {
        let invalid = || Error::Message(format!("expected a GitHub pull request URL, got '{url}'"));
        let raw = PullRequest::try_from(url.to_owned()).map_err(|_| invalid())?;
        let (repo, num) = raw
            .as_str()
            .trim_start_matches("https://github.com/")
            .rsplit_once("/pull/")
            .ok_or_else(invalid)?;
        if repo.split('/').any(|s| matches!(s, "." | "..")) {
            return Err(invalid());
        }
        Ok(Self {
            repo: repo.to_ascii_lowercase(),
            number: num.parse().map_err(|_| invalid())?,
        })
    }
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
pub(crate) struct Identity {
    pub kind: String,
    pub session: String,
}
impl Identity {
    pub(crate) fn valid(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "claude" | "codex" | "agy" | "pi" | "cursor"
        ) && token(&self.session)
    }
    pub(crate) fn worker(pane: &str, agent: &Value) -> Result<Self> {
        let kind = field(agent, "agent");
        let data = &agent["agent_session"];
        let raw = field(data, "value");
        let invalid = |s: &str| Error::Message(format!("cannot identify the Herdr session: {s}"));
        if matches!(kind, "pi" | "agy") && agent["pane_id"] != pane {
            return Err(invalid(if kind == "pi" {
                "Herdr returned a different pi pane"
            } else {
                "Herdr returned a different Gemini pane"
            }));
        }
        let hash = |s: &str| hex::encode(Sha256::digest(s));
        let session = match kind {
            "pi" if data["kind"] != "path" => return Err(invalid("pi reported no session path")),
            "pi" if !raw.starts_with('/') => return Err(invalid("invalid pi session path")),
            "pi" => format!("pi-session-{}", hash(raw)),
            "agy" if data.is_null() => format!("agy-pane-{}", hash(pane)),
            _ if !token(raw) => return Err(invalid("invalid worker session id")),
            _ => raw.into(),
        };
        let id = Self {
            kind: kind.into(),
            session,
        };
        if !id.valid() {
            return Err(Error::Message(
                "the writing session must be Claude, Codex, Gemini, Cursor or pi".into(),
            ));
        }
        Ok(id)
    }
    pub(crate) fn independent(&self, author: &Self) -> bool {
        self.session != author.session
            && (self.kind != "agy"
                || author.kind != "agy"
                || self.session.starts_with("agy-pane-") == author.session.starts_with("agy-pane-"))
    }
}
pub(crate) fn field<'a>(data: &'a Value, key: &str) -> &'a str {
    data[key].as_str().unwrap_or_default()
}
pub(crate) fn login(actor: &Value) -> String {
    field(actor, "login").to_lowercase()
}
pub(crate) fn identity(data: &Value, head: &str) -> Option<Identity> {
    if data["head"] != head {
        return None;
    }
    serde_json::from_value::<Identity>(data.clone())
        .ok()
        .filter(Identity::valid)
}
pub(crate) fn approved(review: &Value, record: &Value, authors: &[Identity], head: &str) -> bool {
    let Some(id) = identity(record, head) else {
        return false;
    };
    if review["commit"]["oid"] != head
        || record["event"] != review["state"]
        || !authors.iter().all(|a| id.independent(a))
    {
        return false;
    }
    is_approval(review)
}
pub(crate) fn is_approval(review: &Value) -> bool {
    match field(review, "state") {
        "APPROVED" => true,
        "COMMENTED" => field(review, "body").lines().next() == Some("Verdict: APPROVE"),
        _ => false,
    }
}
pub(crate) fn lines(issues: [Option<String>; 3], head: &str, enabled: bool) -> String {
    let labels = ["independent review", "finalize sweep", "pr-defend"];
    let pass = [
        format!("recorded approval on {head}"),
        if enabled {
            format!("verified on {head}")
        } else {
            "disabled by the live base settings".into()
        },
        format!("recorded on {head}"),
    ];
    issues
        .into_iter()
        .enumerate()
        .map(|(i, issue)| {
            let status = if issue.is_some() { "FAIL" } else { "PASS" };
            let detail = issue.as_ref().unwrap_or(&pass[i]);
            format!(
                "{status} {} - {}",
                labels[i],
                detail.replace(['\r', '\n'], " ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod evidence_tests;
#[cfg(test)]
mod sessions;

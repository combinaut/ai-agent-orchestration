mod acceptance;
pub(crate) mod approval;
pub(crate) mod post;
pub(crate) mod records;
use super::{
    github::{Client, jitter, now},
    settings,
};
use crate::domain::reviews::{
    Sha,
    gate::{Pr, field, login},
    github::{Error, Gh, Request, Result, Time, gate::Verified},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;

pub(crate) struct Read<'a> {
    pub client: &'a Client,
    pub deadline: Option<Time>,
}
pub(crate) fn error(e: impl ToString) -> Error {
    let message = e.to_string();
    drop(e);
    Error::Message(message)
}
fn cache_root() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::home_dir().map(|p| p.join(".cache")))
}
pub(crate) const CONFIG: &str = ".orchestration.toml";
pub(crate) struct Policy {
    pub required: bool,
    pub finalize: bool,
}
pub(crate) fn policy(repo: &str, base: &str, text: &str) -> Result<Policy> {
    let values = crate::domain::settings::committed(&format!("{repo}@{base}:{CONFIG}"), text)
        .map_err(error)?;
    Ok(Policy {
        required: values
            .get("ORCH_REVIEW_ACCEPTANCE_GATE")
            .is_none_or(|v| v != "0"),
        finalize: values
            .get("ORCH_REVIEW_FINALIZE_COMMANDS")
            .is_none_or(|v| !v.is_empty()),
    })
}
pub(crate) fn attribution_trailer() -> Result<bool> {
    Ok(settings::values()
        .map_err(error)?
        .get("ORCH_REVIEW_ATTRIBUTION_TRAILER")
        .is_none_or(|v| v != "0"))
}
impl Read<'_> {
    pub(crate) fn json(&self, args: &[&str]) -> Result<Value> {
        self.query(&args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }
    fn query(&self, args: &[String]) -> Result<Value> {
        let bytes = self.bytes(args)?;
        serde_json::from_slice(&bytes).map_err(|e| {
            let command = args
                .iter()
                .take(2)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            error(format!("gh {command} returned invalid JSON: {e}"))
        })
    }
    fn bytes(&self, args: &[String]) -> Result<Vec<u8>> {
        let start = now();
        let remaining = self.deadline.map_or(45., |end| end.left(start).min(45.));
        if remaining <= 0. {
            return Err(error("GitHub read deadline exceeded"));
        }
        let deadline = start.after(remaining);
        let result = if matches!(args, [verb, endpoint, ..] if verb == "api" && endpoint != "graphql")
        {
            self.client.read_rest(args, deadline).map_err(|e| match e {
                Error::Deadline(_) => error(format!("gh api {} deadline exceeded", args[1])),
                other => other,
            })?
        } else {
            self.client.invoke(&Request {
                args,
                caller: "orch_gate.py",
                deadline,
                input: None,
                base: 60.,
                jitter: jitter(1., 5.),
            })?
        };
        if result.code != 0 {
            return Err(error(
                result
                    .stderr
                    .trim()
                    .lines()
                    .last()
                    .unwrap_or("gh pr view failed"),
            ));
        }
        Ok(result.stdout)
    }
    pub(crate) fn viewer(&self) -> Result<String> {
        let user = login(&self.json(&["api", "user"])?);
        if user.is_empty() {
            return Err(error("cannot read the authenticated GitHub login"));
        }
        Ok(user)
    }
    pub(crate) fn own(&self, viewer: Option<&str>) -> Result<String> {
        let values = settings::values().map_err(error)?;
        let name = &values["ORCH_PR_AUTHOR"];
        if name == "@me" {
            return viewer.map_or_else(|| self.viewer(), |s| Ok(s.into()));
        }
        Ok(name.to_lowercase())
    }
    fn remote(&self, repo: &str, base: &str) -> Result<Policy> {
        Sha::parse("base", base).map_err(|_| error("the PR response has no valid base.sha"))?;
        let tree = self.json(&["api", &format!("repos/{repo}/git/trees/{base}")])?;
        let entries = tree["tree"]
            .as_array()
            .ok_or_else(|| error("missing GitHub tree"))?;
        let Some(entry) = entries.iter().find(|e| e["path"] == CONFIG) else {
            if tree["truncated"] == true {
                return Err(error("incomplete GitHub tree"));
            }
            return policy(repo, base, "");
        };
        let sha = field(entry, "sha");
        Sha::parse("blob", sha).map_err(error)?;
        let blob = self.json(&["api", &format!("repos/{repo}/git/blobs/{sha}")])?;
        let data = blob["content"]
            .as_str()
            .ok_or_else(|| error("missing settings blob"))?;
        let bytes = STANDARD
            .decode(data.replace(['\r', '\n'], ""))
            .map_err(error)?;
        policy(repo, base, std::str::from_utf8(&bytes).map_err(error)?)
    }
}
pub(crate) fn snapshot(data: &Value, selector: Option<&str>) -> Result<(Verified, Pr)> {
    let url = field(data, "url");
    let pr = Pr::parse(url)?;
    let head = field(data, "headRefOid");
    Sha::parse("head", head).map_err(|_| error("GitHub returned an invalid head SHA"))?;
    if let Some(s) = selector
        && s.starts_with("https://github.com/")
        && Pr::parse(s)? != pr
    {
        return Err(error("GitHub returned a different pull request"));
    }
    Ok((
        Verified {
            url: url.into(),
            head: head.into(),
        },
        pr,
    ))
}
pub(crate) use acceptance::failure;
pub(crate) mod dispatch;
pub(crate) mod list;
pub(crate) mod sweep;

#[test]
fn expired_deadline_starts_no_read() {
    let client = Client::new().unwrap();
    let api = Read {
        client: &client,
        deadline: Some(now()),
    };
    assert_eq!(
        api.json(&["api", "user"]).unwrap_err().to_string(),
        "GitHub read deadline exceeded"
    );
}

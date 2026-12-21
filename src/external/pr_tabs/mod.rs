mod herdr;
mod ownership;
mod questions;

use super::{github, paths::Paths, settings};
use crate::domain::{
    pr_tabs::{Backend, Graphql, Result},
    reviews::github::{Error, Gh, Reply, Request},
};
use serde_json::Value;
use std::{env, path::PathBuf};

pub(crate) struct Host;

pub(crate) fn log_path() -> PathBuf {
    env::var_os("PR_TABS_LOG")
        .filter(|s| !s.is_empty())
        .map_or_else(
            || {
                env::home_dir()
                    .unwrap_or_default()
                    .join(".claude/chrome-pr-tabs/host.log")
            },
            PathBuf::from,
        )
}

impl Backend for Host {
    fn graphql(&self, query: Graphql) -> Result<(Value, String)> {
        let mut args = vec![
            "api".into(),
            "graphql".into(),
            "-f".into(),
            format!("query={}", query.query),
        ];
        for (name, value) in query.variables {
            let (flag, value) = match &value {
                Value::String(s) => ("-f", s.clone()),
                _ => ("-F", value.to_string()),
            };
            args.extend([flag.into(), format!("{name}={value}")]);
        }
        let deadline = github::now().after(30.);
        let reply = github::Client::new()
            .and_then(|client| {
                client.invoke(&Request {
                    args: &args,
                    input: None,
                    caller: "pr_tabs_host",
                    base: 60.,
                    jitter: github::jitter(1., 5.),
                    deadline,
                })
            })
            .map_err(|e| match e {
                Error::Deadline(_) => "gh timed out after 30s".into(),
                _ => e.to_string(),
            })?;
        graphql_response(&reply)
    }

    fn settings(&self) -> Result<crate::domain::settings::Values> {
        settings::values().map_err(|_| {
            let path = env::var_os("ORCH_CONFIG")
                .map(PathBuf::from)
                .or_else(|| {
                    Paths::for_settings()
                        .ok()
                        .map(|p| p.orch.settings().to_owned())
                })
                .unwrap_or_default();
            format!(
                "Cannot load PR-tabs settings from {}: CalledProcessError",
                path.display()
            )
        })
    }

    fn owners(&self) -> Value {
        ownership::owners()
    }

    fn panes(&self, keys: &[String]) -> Result<Value> {
        herdr::panes(keys)
    }

    fn focus(&self, key: &str) -> Result<Value> {
        herdr::focus(key)
    }
}

fn graphql_response(reply: &Reply) -> Result<(Value, String)> {
    let mut payload: Value = serde_json::from_slice(&reply.stdout).unwrap_or_default();
    let errors = payload["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v.is_object())
        .map(|v| crate::domain::pr_tabs::python_string(&v["message"]))
        .collect::<Vec<_>>()
        .join("; ");
    let stderr = reply.stderr.trim();
    let failure = if !errors.is_empty() {
        errors
    } else if !stderr.is_empty() && stderr != format!("gh failed (exit {})", reply.code) {
        stderr.into()
    } else if reply.code == 0 {
        "GitHub returned no data".into()
    } else {
        format!("gh exited {}", reply.code)
    };
    let failure = failure.chars().take(300).collect::<String>();
    if !payload["data"].is_object() {
        return Err(failure);
    }
    Ok((payload["data"].take(), failure))
}

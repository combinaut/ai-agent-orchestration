mod finish;
use finish::finish;
mod checkout;
mod command;
mod evidence;
mod pane;
use super::{
    Read, Result,
    approval::rows,
    error,
    list::{self, ledger},
};
use crate::{
    domain::reviews::{
        dispatch::{Sweep, Task},
        list::ledger::{self as history, Change},
    },
    external::github::Client,
};
use checkout::Checkout;
use pane::Pane;
use serde_json::{Value, json};
use std::env;
fn mark(task: &Task<'_>, pane: Option<&Pane>, state: &str, reason: Option<&str>) -> Result<()> {
    let mut record = json!({"state":state,"agent":task.agent,"pane":pane.map(|p|&p.id)});
    if let Some(reason) = reason {
        record["reason"] = json!(reason);
    }
    let saved = ledger::update(task.url, task.sha, &Change::Mark, record)?;
    if let Some(saved) = saved {
        println!("{saved}");
    }
    Ok(())
}
fn release(task: &Task<'_>) -> Result<()> {
    ledger::update(task.url, task.sha, &Change::Release, json!({}))?;
    println!("RELEASED {}", task.sha);
    Ok(())
}
struct Snapshot {
    me: String,
    seen: String,
}
fn reviews(task: &Task<'_>, api: &Read<'_>) -> Result<Value> {
    api.pages(&format!(
        "repos/{}/pulls/{}/reviews",
        task.repo, task.number
    ))
}
fn snapshot(task: &Task<'_>, api: &Read<'_>) -> Result<Snapshot> {
    let me = api.text(&["api", "user", "--jq", ".login"])?;
    let data = reviews(task, api)?;
    let seen = history::ids(&history::submitted(rows(&data), &me));
    Ok(Snapshot { me, seen })
}
pub(crate) fn run(args: &[String]) -> Result<u8> {
    let task = Task::parse(args)?;
    let model = list::model()?;
    let extra = env::var("ORCH_REVIEW_EXTRA_STEPS").unwrap_or_default();
    if extra.len() > 16_384 {
        return Err(error("EXTRA STEPS TOO LONG"));
    }
    let client = Client::new()?;
    let api = Read {
        client: &client,
        deadline: None,
    };
    if !claim(&task)? {
        return Ok(3);
    }
    dispatch(&task, &api, &extra, &model)
}
fn dispatch(task: &Task<'_>, api: &Read<'_>, extra: &str, model: &str) -> Result<u8> {
    let (before, checkout) = prepare(task, api).inspect_err(|_| {
        let _ = release(task);
    })?;
    let (pane, prompt, disabled) = open(task, &checkout, extra)?;
    let session = match pane.start(task, &checkout, model) {
        Ok(id) => id,
        Err(e) => return failed(task, &pane, &checkout, &e.to_string()),
    };
    mark(task, Some(&pane), "pending", None)?;
    let delivered = pane.send(task.agent, &session, &prompt);
    if let Err(e) = &delivered {
        eprintln!("{e}");
    }
    finish(
        task,
        api,
        &checkout,
        &pane,
        &before,
        disabled,
        delivered.unwrap_or(pane::Delivery::Uncertain),
    )?;
    println!("DONE {} {}", task.agent, pane.id);
    Ok(0)
}
fn claim(task: &Task<'_>) -> Result<bool> {
    let claim = Change::Claim(task.kind == "re-request");
    if ledger::update(
        task.url,
        task.sha,
        &claim,
        json!({"agent":task.agent,"pane":null}),
    )?
    .is_none()
    {
        println!("TAKEN {}", task.sha);
        return Ok(false);
    }
    println!("CLAIMED {}", task.sha);
    Ok(true)
}
fn failed(task: &Task<'_>, pane: &Pane, checkout: &Checkout, why: &str) -> Result<u8> {
    if why.starts_with("HOOKS UNTRUSTED") {
        println!("{why}");
        mark(task, Some(pane), "blocked", Some("hooks need review"))?;
        pane.close(task, checkout)?;
    } else {
        println!("START FAILED");
        if pane.close(task, checkout)? {
            release(task)?;
        }
    }
    Err(error(why))
}
fn prepare(task: &Task<'_>, api: &Read<'_>) -> Result<(Snapshot, Checkout)> {
    let before = snapshot(task, api).map_err(|_| {
        error(format!(
            "SNAPSHOT FAILED could not read the reviews of {}; prompt not sent",
            task.url
        ))
    })?;
    Ok((before, checkout::create(task, api)?))
}
fn open(task: &Task<'_>, checkout: &Checkout, extra: &str) -> Result<(Pane, String, bool)> {
    let sweep = evidence::preflight(task, checkout);
    let disabled = matches!(sweep, Ok(Sweep::Disabled));
    let result = sweep
        .and_then(|s| {
            task.prompt(
                checkout.remote,
                &s,
                extra,
                &checkout.rules,
                super::attribution_trailer()?,
            )
        })
        .and_then(|prompt| Ok((Pane::open(task, checkout)?, prompt, disabled)));
    if result.is_err() {
        checkout.remove(task)?;
        let saved = ledger::load()?;
        if saved[task.url]["heads"][task.sha]["state"] == "pending" {
            release(task)?;
        }
    }
    result
}
fn check_hooks(screen: &str) -> Result<()> {
    let lower = screen.to_lowercase();
    if lower.contains("hook needs review before") || lower.contains("hooks need review before") {
        let hooks = [
            "PostToolUse",
            "PreToolUse",
            "SessionEnd",
            "SessionStart",
            "UserPromptSubmit",
        ]
        .into_iter()
        .filter(|h| screen.contains(h))
        .collect::<Vec<_>>();
        let names = if hooks.is_empty() {
            "unknown hooks".into()
        } else {
            hooks.join(" ")
        };
        return Err(error(format!("HOOKS UNTRUSTED {names}")));
    }
    Ok(())
}

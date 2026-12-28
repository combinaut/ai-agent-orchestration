use super::{
    Result, Task,
    checkout::Checkout,
    command::{Output, capture},
    error,
};
use crate::domain::reviews::dispatch::Sweep;
use std::env;
use subprocess::Exec;
pub(super) fn verify(
    task: &Task<'_>,
    checkout: &Checkout,
    review: &serde_json::Value,
) -> Result<Output> {
    let id = review["id"]
        .as_u64()
        .ok_or_else(|| error("missing approval id"))?;
    gate(task, checkout, Some(id))
}
fn gate(task: &Task<'_>, checkout: &Checkout, review: Option<u64>) -> Result<Output> {
    let cmd = Exec::cmd(env::current_exe()?).cwd(&checkout.path).args([
        "sweep", "record", "gate", "--pr", task.url, "--head", task.sha,
    ]);
    let cmd = match review {
        Some(id) => cmd.args(["--review-id", &id.to_string()]),
        None => cmd.arg("--discover"),
    };
    capture(cmd, 180)
}
fn value<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    s.lines().rev().find_map(|line| line.strip_prefix(prefix))
}
pub(super) fn preflight(task: &Task<'_>, checkout: &Checkout) -> Result<Sweep> {
    let result = gate(task, checkout, None)?;
    print!("{}", result.text);
    if result.code > 1 {
        return Err(error(format!(
            "GATE UNAVAILABLE {} {}",
            task.sha,
            result.text.trim()
        )));
    }
    if result.text.lines().any(|s| s == "SWEEP_DISABLED") {
        return Ok(Sweep::Disabled);
    }
    if result.code == 0 || result.text.lines().any(|s| s == "RECORD_REUSABLE") {
        let id = value(&result.text, "RECORD_COMMENT ")
            .ok_or_else(|| error("missing sweep comment id"))?;
        return Ok(Sweep::Published(
            format!("{}#issuecomment-{id}", task.url),
            "read the record".into(),
            record_id(&result.text)?,
        ));
    }
    sweep(task, checkout)
}
fn sweep(task: &Task<'_>, checkout: &Checkout) -> Result<Sweep> {
    let base = format!("{}/{}", checkout.remote, checkout.base);
    let name = format!("review-{}-sweep", task.agent);
    let command = Exec::cmd("heavy-slot")
        .cwd(&checkout.path)
        .args(["take", &name, "--note", "orch sweep", "--"])
        .arg(env::current_exe()?)
        .args([
            "sweep",
            "run",
            "--pr",
            task.url,
            "--head",
            task.sha,
            "--base-ref",
            &base,
        ]);
    report(task, &capture(command, 6300)?)
}
fn report(task: &Task<'_>, result: &Output) -> Result<Sweep> {
    print!("{}", result.text);
    if result.code != 0 {
        println!("SWEEP FAILED exit {}", result.code);
        if !matches!(result.code, 6 | 75) {
            super::mark(
                task,
                None,
                "blocked",
                Some(&format!("sweep failed: exit {}", result.code)),
            )?;
        }
        return Err(error("sweep failed"));
    }
    let comment = value(&result.text, "COMMENT ").ok_or_else(|| error("missing sweep comment"))?;
    let fixes = value(&result.text, "OK open_fix=")
        .and_then(|v| v.split_whitespace().next())
        .unwrap_or("read the record");
    Ok(Sweep::Published(
        comment.into(),
        fixes.into(),
        record_id(&result.text)?,
    ))
}
fn record_id(text: &str) -> Result<String> {
    value(text, "RECORD_ID ")
        .filter(|id| crate::domain::reviews::record::lower_hex(id, 64))
        .map(str::to_owned)
        .ok_or_else(|| error("missing sweep record id"))
}

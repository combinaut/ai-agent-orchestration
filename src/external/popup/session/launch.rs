use super::{LIMIT, TICK};
use serde_json::Value;
use std::{
    env, io, thread,
    time::{Duration, Instant},
};
use subprocess::{Exec, Redirection};

pub(super) fn launch(name: &str, token: &str, page: Option<&str>) -> io::Result<()> {
    let binary = env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into());
    let plugin = format!("combinaut.{name}");
    let assignment = format!("ORCH_{}_POPUP_TOKEN={token}", name.to_uppercase());
    let base = [
        "plugin",
        "pane",
        "open",
        "--plugin",
        &plugin,
        "--entrypoint",
        "view",
    ];
    let mut with_token = base.to_vec();
    with_token.extend(["--env", &assignment]);
    if let Some(page) = page {
        with_token.extend(["--env", page]);
    }
    open(&binary, &base, &with_token, page.is_none())
}

fn open(binary: &str, base: &[&str], with_token: &[&str], fallback: bool) -> io::Result<()> {
    let mut args = with_token;
    let start = Instant::now();
    loop {
        let (ok, message) = command(binary, args)?;
        let data: Value = serde_json::from_str(message.trim()).unwrap_or_default();
        if ok && data["error"].is_null() {
            return Ok(());
        }
        if data["error"]["code"] == "server_not_running" {
            return Err(io::Error::other("Herdr is not running."));
        }
        let lower = message.to_lowercase().replace('_', " ");
        if fallback
            && args.len() > base.len()
            && (lower.contains("env") || lower.contains("unknown "))
        {
            args = base;
            continue;
        }
        if data["error"]["code"] != "ui_busy" || start.elapsed() >= Duration::from_secs(3) {
            return Err(io::Error::other(message));
        }
        thread::sleep(TICK);
    }
}

fn command(binary: &str, args: &[&str]) -> io::Result<(bool, String)> {
    let mut job = Exec::cmd(binary)
        .args(args.iter().copied())
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Merge)
        .start()
        .map_err(io::Error::other)?;
    let deadline = Instant::now() + LIMIT;
    let result = job
        .communicate()
        .map_err(io::Error::other)?
        .limit_time(LIMIT)
        .limit_size(1 << 20)
        .read();
    if let Ok((out, _)) = result
        && let Some(status) = job
            .wait_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(io::Error::other)?
    {
        return Ok((status.success(), String::from_utf8_lossy(&out).into_owned()));
    }
    let _ = job.kill();
    Err(io::Error::other("Herdr popup launch timed out"))
}

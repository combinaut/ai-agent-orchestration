use super::runner::Pool;
use crate::domain::reviews::{
    gate::field,
    sweep::jobs::{Answer, Job},
};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::Path,
    time::{Duration, Instant},
};
use subprocess::{Exec, ExecExt, Redirection, unix::JobExt};
const LIMIT: usize = 4 * 1024 * 1024;
const TICK: Duration = Duration::from_millis(50);
fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn command(pool: &Pool<'_>, job: &Job, dir: &Path) -> Result<Exec, String> {
    let schema = job.schema().to_string();
    let model = pool.model;
    let command = Exec::cmd(pool.runtime);
    if pool.runtime == "claude" {
        return Ok(claude(command, model, &schema, pool.folder));
    }
    let path = dir.join("schema.json");
    fs::write(&path, schema).map_err(message)?;
    Ok(command
        .args(["exec", "-m", model, "-C"])
        .arg(std::env::current_dir().map_err(message)?)
        .args([
            "-s",
            "read-only",
            "--ignore-user-config",
            "-c",
            "project_doc_max_bytes=0",
            "--json",
            "--output-schema",
        ])
        .arg(path)
        .arg("-o")
        .arg(dir.join("answer.json"))
        .arg("-"))
}
fn claude(command: Exec, model: &str, schema: &str, folder: &Path) -> Exec {
    command
        .args([
            "-p",
            "--model",
            model,
            "--output-format",
            "json",
            "--json-schema",
            schema,
            "--permission-mode",
            "dontAsk",
            "--setting-sources",
            "user",
            "--strict-mcp-config",
            "--tools",
            "Read,Grep,Glob",
            "--add-dir",
        ])
        .arg(folder)
        .args([
            "--allowedTools",
            "Read",
            "Grep",
            "Glob",
            "--disallowedTools",
            "Edit",
            "Write",
            "NotebookEdit",
        ])
}
pub(super) fn run(pool: &Pool<'_>, job: &Job) -> Result<Answer, String> {
    let dir = tempfile::tempdir().map_err(message)?;
    let mut cmd = command(pool, job, dir.path())?;
    for key in [
        "PYTHONPATH",
        "PYTHONHOME",
        "PYTHONUSERBASE",
        "PYTHONSTARTUP",
        "PYTHONSAFEPATH",
        "NODE_OPTIONS",
        "NODE_PATH",
        "NODE_EXTRA_CA_CERTS",
        "BASH_ENV",
        "ENV",
    ] {
        cmd = cmd.env_remove(key);
    }
    let end = Instant::now()
        .checked_add(pool.timeout)
        .unwrap_or(pool.deadline)
        .min(pool.deadline);
    pool.check()?;
    let mut child = cmd
        .stdin(job.prompt.clone().into_bytes())
        .stdout(Redirection::Pipe)
        .stderr(Redirection::Pipe)
        .setpgid()
        .start()
        .map_err(message)?;
    let result = collect(pool, &mut child, end);
    let _ = child.send_signal_group(signal_hook::consts::SIGKILL);
    let _ = child.wait_timeout(Duration::from_secs(1));
    child.detach();
    let bytes = result?;
    parse(pool.runtime, &bytes, dir.path(), job).map_err(|e| format!("unreadable answer: {e}"))
}
fn collect(pool: &Pool<'_>, child: &mut subprocess::Job, end: Instant) -> Result<Vec<u8>, String> {
    let mut reader = child
        .communicate()
        .map_err(message)?
        .limit_size(LIMIT)
        .limit_time(TICK);
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    loop {
        pool.check()?;
        if Instant::now() >= end {
            return Err(format!("timed out after {}s", pool.timeout.as_secs()));
        }
        let result = reader.read_to(&mut stdout, &mut stderr);
        if stdout.len() + stderr.len() >= LIMIT {
            return Err("oversized output".into());
        }
        match result {
            Ok(()) => break,
            Err(e) if e.kind() == io::ErrorKind::TimedOut => (),
            Err(e) => return Err(message(e)),
        }
    }
    wait(pool, child, end, &stderr)?;
    Ok(stdout)
}
fn wait(
    pool: &Pool<'_>,
    child: &subprocess::Job,
    end: Instant,
    stderr: &[u8],
) -> Result<(), String> {
    loop {
        pool.check()?;
        if Instant::now() >= end {
            return Err("timed out".into());
        }
        let Some(status) = child.wait_timeout(TICK).map_err(message)? else {
            continue;
        };
        if status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(stderr);
        return Err(format!(
            "exited {}: {}",
            status.code().unwrap_or(1),
            text.trim().lines().last().unwrap_or("")
        ));
    }
}
fn parse(runtime: &str, bytes: &[u8], dir: &Path, job: &Job) -> Result<Answer, String> {
    if runtime == "claude" {
        let data: Value = serde_json::from_slice(bytes).map_err(message)?;
        if data["is_error"] == true {
            return Err(format!("claude reported an error: {}", data["result"]));
        }
        let value = if data["structured_output"].is_null() {
            serde_json::from_str(field(&data, "result")).map_err(message)?
        } else {
            data["structured_output"].clone()
        };
        return job.check(field(&data, "session_id"), &value);
    }
    let mut buffer = vec![];
    fs::File::open(dir.join("answer.json"))
        .map_err(message)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut buffer)
        .map_err(message)?;
    if buffer.len() > LIMIT {
        return Err("oversized answer".into());
    }
    let value = serde_json::from_slice(&buffer).map_err(message)?;
    for line in bytes.split(|b| *b == b'\n').filter(|s| s.starts_with(b"{")) {
        let event: Value = serde_json::from_slice(line).map_err(message)?;
        if event["type"] == "thread.started" {
            return job.check(field(&event, "thread_id"), &value);
        }
    }
    Err("missing thread id".into())
}

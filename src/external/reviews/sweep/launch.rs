use super::runner::Pool;
use crate::domain::reviews::sweep::jobs::Job;
use std::{env, fs, path::Path};
use subprocess::Exec;
fn message(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(super) fn command(pool: &Pool<'_>, job: &Job, dir: &Path) -> Result<Exec, String> {
    let schema = job.schema().to_string();
    let model = pool.model;
    let command = executable(pool.runtime)?;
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
fn executable(runtime: &str) -> Result<Exec, String> {
    let path = env::var_os("PATH")
        .and_then(|paths| {
            env::split_paths(&paths)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(runtime))
                .find(|p| p.is_file())
        })
        .ok_or_else(|| {
            if runtime == "codex" {
                "codex is not on PATH; use --runtime claude".into()
            } else {
                format!("{runtime} is not on PATH")
            }
        })?;
    Ok(Exec::cmd(path))
}

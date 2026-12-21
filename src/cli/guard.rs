mod adapter;
#[cfg(test)]
mod tests;
use crate::{
    domain::guard::{self, Facts},
    external::guard::System,
};
use serde_json::{Value, json};
use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Clone, Copy, clap::Args)]
pub(super) struct Options {
    /// Read an agy tool event and emit a permission decision.
    #[arg(long)]
    agy: bool,
    /// Deny confirmation requests for the Codex Bash hook.
    #[arg(long, conflicts_with = "agy")]
    codex: bool,
    /// Return status 1 on invalid Bash input.
    #[arg(long)]
    strict_errors: bool,
}
const DOWNLOAD: &str = "downloads and runs a script";
const ASK_FIRST: &str = "downloads and runs a script; ask the user first";
const EVENT: &str = "The agy hook could not read the command or its working directory.";
const ERROR: &str = "The agy hook could not obtain a valid decision from the shared Bash guard.";
enum Request {
    Skip,
    Check(String, PathBuf),
}
fn string(v: &Value) -> Option<String> {
    let raw = v.as_str()?;
    let text = raw.trim();
    if !text.starts_with('"') {
        return Some(raw.into());
    }
    let mut strings = serde_json::Deserializer::from_str(text).into_iter::<String>();
    let Ok(decoded) = strings.next()? else {
        return None;
    };
    if strings.byte_offset() == text.len() {
        Some(decoded)
    } else {
        Some(raw.into())
    }
}
fn directory(v: &Value) -> Option<PathBuf> {
    let p = string(v)?;
    let scheme = p.split_once(':').is_some_and(|(a, _)| {
        a.starts_with(|c: char| c.is_ascii_alphabetic())
            && a.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if p.is_empty()
        || p.trim() != p
        || p.contains(['"', '\0', '\n', '\r'])
        || scheme
        || p.starts_with('\'') && p.ends_with('\'')
    {
        return None;
    }
    Some(p.into())
}
fn cwd(event: &Value, requested: &Value) -> Option<PathBuf> {
    let extra = if requested.is_null() {
        PathBuf::new()
    } else {
        directory(requested)?
    };
    if extra.is_absolute() {
        return Some(extra);
    }
    let base = if event["cwd"].is_null() {
        directory(&event["workspacePaths"][0])?
    } else {
        directory(&event["cwd"])?
    };
    Some(base.join(extra))
}
fn agy(event: &Value) -> Option<Request> {
    let call = &event["toolCall"];
    let args = &call["args"];
    let (cmd, dir) = match call["name"].as_str()? {
        "run_command" => (&args["CommandLine"], &args["Cwd"]),
        "manage_task" => {
            let action = string(&args["Action"])?;
            if action.trim().is_empty() || action.contains('"') {
                return None;
            }
            if action != "send_input" {
                return Some(Request::Skip);
            }
            (&args["Input"], &Value::Null)
        }
        name if name.trim().is_empty() => return None,
        _ => return Some(Request::Skip),
    };
    Some(Request::Check(string(cmd)?, cwd(event, dir)?))
}
fn bash(event: &Value) -> Option<Request> {
    if let Some(tool) = event.get("tool_name") {
        match tool.as_str()?.trim() {
            "" => return None,
            "Bash" => {}
            _ => return Some(Request::Skip),
        }
    }
    Some(Request::Check(
        event["tool_input"]["command"].as_str()?.into(),
        event["cwd"]
            .as_str()
            .filter(|dir| !dir.is_empty() && !dir.contains('\0'))?
            .into(),
    ))
}
fn log(home: &Path, kind: &str, error: &str) {
    let path = home.join(".claude/hooks/guard-bash.log");
    let now = jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string();
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{now} {kind}: {}", error.replace('\n', " "));
    }
}
fn invalid(opts: Options, f: &System) -> ExitCode {
    if opts.agy {
        log(&f.home(), "guard-bash-agy fail-closed", EVENT);
        println!("{}", reply(Some(EVENT)));
        return ExitCode::SUCCESS;
    }
    let reason = "Cannot read the Bash hook command or its working directory.";
    log(&f.home(), "guard-bash fail-closed", reason);
    if opts.strict_errors {
        return ExitCode::FAILURE;
    }
    eprintln!("{reason}");
    ExitCode::from(guard::DENIED)
}
fn reply(reason: Option<&str>) -> Value {
    reason.map_or_else(
        || json!({"decision":"auto_approve"}),
        |r| json!({"decision":"deny","reason":r}),
    )
}
pub(super) fn run(opts: Options) -> ExitCode {
    let system = System::new();
    let Ok(event) = serde_json::from_reader(io::stdin().lock()) else {
        return invalid(opts, &system);
    };
    let request = if opts.agy { agy(&event) } else { bash(&event) };
    let (command, dir) = match request {
        Some(Request::Skip) => return ExitCode::SUCCESS,
        Some(Request::Check(cmd, dir)) => (cmd, dir),
        None => return invalid(opts, &system),
    };

    if opts.agy {
        println!("{}", adapter::decide(&system, &command, &dir));
        return ExitCode::SUCCESS;
    }
    let (status, reason) = match guard::decide(&system, &command, &dir) {
        guard::Decision::Allow => return ExitCode::SUCCESS,
        guard::Decision::Ask(_) if opts.codex => (guard::DENIED, ASK_FIRST.to_owned()),
        guard::Decision::Ask(url) => {
            println!("{}", approval(&url));
            return ExitCode::SUCCESS;
        }
        guard::Decision::Deny(error) => (error.exit_code(), error.to_string()),
    };
    if reason.starts_with("script scan budget exhausted") {
        log(&system.home(), "guard-bash scan-budget", &reason);
    }
    eprintln!("{reason}");
    ExitCode::from(status)
}

fn approval(url: &str) -> Value {
    json!({"hookSpecificOutput":{
        "hookEventName":"PreToolUse",
        "permissionDecision":"ask",
        "permissionDecisionReason":format!("{DOWNLOAD}: {url}")
    }})
}

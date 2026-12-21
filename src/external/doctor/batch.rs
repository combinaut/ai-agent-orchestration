use super::{Duration, Exec, PathBuf, env, fs, io, variable};
use crate::domain::doctor::command;
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    io::{Read, Seek, SeekFrom, Write},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt},
        process::CommandExt,
    },
    process::{Child, Command, ExitCode},
};
use subprocess::{ExecExt, Redirection};

fn folder() -> PathBuf {
    variable("XDG_STATE_HOME")
        .map_or_else(
            || PathBuf::from(variable("HOME").unwrap_or_default()).join(".local/state"),
            PathBuf::from,
        )
        .join("orch-doctor")
}
fn tail() -> io::Result<String> {
    let mut file = fs::File::open(folder().join("updates.log"))?;
    let offset = file.metadata()?.len().saturating_sub(32768);
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![];
    file.take(32768).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into())
}
pub(crate) fn log() -> String {
    match tail() {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(_) => "Cannot read the tool update log.".into(),
    }
}
pub(crate) fn start(commands: &[&[String]]) -> io::Result<Child> {
    let dir = folder();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join("updates.lock"))?;
    lock.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => io::Error::other("Another update batch is running."),
        fs::TryLockError::Error(e) => e,
    })?;
    let mut plan = tempfile::tempfile()?;
    serde_json::to_writer(&plan, commands)?;
    plan.rewind()?;
    let log = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(dir.join("updates.log"))?;
    Command::new(env::current_exe()?)
        .arg("doctor-batch")
        .process_group(0)
        .stdin(plan)
        .stdout(log)
        .stderr(lock)
        .spawn()
}
fn update(args: &[String]) -> io::Result<bool> {
    let Some((exe, rest)) = args.split_first() else {
        return Ok(false);
    };
    println!("$ {}", command(args));
    io::stdout().flush()?;
    let error_log = fs::File::from(rustix::io::dup(io::stdout())?);
    let job = Exec::cmd(exe)
        .args(rest)
        .setpgid()
        .stdin(Redirection::Null)
        .stderr(error_log)
        .start()?;
    if let Some(status) = job.wait_timeout(Duration::from_secs(600))? {
        println!("[exit {}]", status.code().unwrap_or(1));
        return Ok(status.success());
    }
    if let Some(pid) = i32::try_from(job.pid()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
    job.wait()?;
    println!("[timed out after 600 seconds]");
    Ok(false)
}
pub(crate) fn run() -> ExitCode {
    let Ok(commands) = serde_json::from_reader::<_, Vec<Vec<String>>>(io::stdin().take(65_536))
    else {
        return ExitCode::FAILURE;
    };
    if commands.len() > 4 || commands.iter().any(|args| !approved(args)) {
        return ExitCode::FAILURE;
    }
    let mut failed = false;
    for args in commands {
        failed |= !update(&args).unwrap_or_else(|e| {
            println!("[failed to start: {e}]");
            false
        });
    }
    println!("Updates finished.");
    ExitCode::from(u8::from(failed))
}

fn approved(args: &[String]) -> bool {
    let Some((exe, rest)) = args.split_first() else {
        return false;
    };
    if !std::path::Path::new(exe).is_absolute() {
        return false;
    }
    let words = rest.iter().map(String::as_str).collect::<Vec<_>>();
    match words.as_slice() {
        ["update"]
        | ["update", "--handoff"]
        | [
            "install",
            "-g",
            "@openai/codex@latest" | "@anthropic-ai/claude-code@latest",
        ] => true,
        ["upgrade", "--cask" | "--formula", name] => !name.starts_with('-') && !name.contains('/'),
        _ => false,
    }
}

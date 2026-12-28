use super::validation::{approved, cleanup, repair};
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

mod execute;
mod status;
pub(crate) use status::{Event, Record, Status};

const MAX_COMMANDS: usize = 512;
const MAX_BYTES: u64 = 65_536;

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
pub(crate) fn start(commands: &[&[String]]) -> io::Result<(Child, Status)> {
    let status = Status::new(&folder())?;
    let child = spawn(commands, &env::current_exe()?, Some(&status))?;
    Ok((child, status))
}
pub(crate) fn start_with(commands: &[&[String]], binary: &std::path::Path) -> io::Result<Child> {
    spawn(commands, binary, None)
}

fn spawn(
    commands: &[&[String]],
    binary: &std::path::Path,
    status: Option<&Status>,
) -> io::Result<Child> {
    let dir = folder();
    let lock = lock(&dir)?;
    let plan = encode(commands)?;
    let log = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(dir.join("updates.log"))?;
    let mut child = Command::new(binary);
    child.env_remove(status::KEY);
    if let Some(status) = status {
        child.env(status::KEY, status.name());
    }
    child
        .arg("doctor-batch")
        .process_group(0)
        .stdin(plan)
        .stdout(log)
        .stderr(lock)
        .spawn()
}
fn ensure_dir(dir: &std::path::Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

fn lock(dir: &std::path::Path) -> io::Result<fs::File> {
    ensure_dir(dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(dir.join("updates.lock"))?;
    lock.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Another update batch is running.",
        ),
        fs::TryLockError::Error(e) => e,
    })?;
    Ok(lock)
}

fn encode(commands: &[&[String]]) -> io::Result<fs::File> {
    let mut plan = tempfile::tempfile()?;
    serde_json::to_writer(&plan, commands)?;
    if plan.metadata()?.len() > MAX_BYTES || commands.len() > MAX_COMMANDS {
        return Err(io::Error::other(
            "Too many fixes. Run selected checks in smaller groups.",
        ));
    }
    plan.rewind()?;
    Ok(plan)
}

fn update(args: &[String]) -> io::Result<Option<usize>> {
    match args {
        [kind] if kind == "prune-slots" => return super::local::prune_slots().map(|()| None),
        [kind, clone, fingerprint] if kind == "prune" => {
            return super::local::prune(clone, fingerprint).map(Some);
        }
        [kind, name, fingerprint] if kind == "retire" => {
            let paths = crate::paths::Paths::from_env().map_err(io::Error::other)?;
            return super::local::retire(&paths.orch.state("bindings"), name, fingerprint)
                .map(|()| None);
        }
        _ => (),
    }
    if let Some(step) = repair(args) {
        println!("{}", step.description());
        return crate::external::setup::repair(step)
            .map_err(io::Error::other)
            .map(|()| None);
    }
    run_tool(args).map(|()| None)
}

fn run_tool(args: &[String]) -> io::Result<()> {
    let Some((exe, rest)) = args.split_first() else {
        return Err(io::Error::other("missing command"));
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
        let message = status
            .code()
            .map_or_else(|| format!("{status:?}"), |code| format!("exit {code}"));
        println!("[{message}]");
        return if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(message))
        };
    }
    if let Some(pid) = i32::try_from(job.pid()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(pid, Signal::KILL);
    }
    job.wait()?;
    Err(io::Error::other("timed out after 600 seconds"))
}
pub(crate) fn run() -> ExitCode {
    let Ok(_lock) = rustix::io::fcntl_dupfd_cloexec(io::stderr(), 3) else {
        return ExitCode::FAILURE;
    };
    if rustix::stdio::dup2_stderr(io::stdout()).is_err() {
        return ExitCode::FAILURE;
    }
    let Ok(mut status) = status::writer() else {
        return ExitCode::FAILURE;
    };
    let Ok(commands) = serde_json::from_reader::<_, Vec<Vec<String>>>(io::stdin().take(MAX_BYTES))
    else {
        return ExitCode::FAILURE;
    };
    if commands.len() > MAX_COMMANDS
        || commands
            .iter()
            .filter(|a| repair(a).is_none() && !cleanup(a))
            .count()
            > 4
        || commands.iter().any(|args| !approved(args))
    {
        println!("Update batch refused. Check the command list and batch size.");
        return ExitCode::FAILURE;
    }
    execute::run(commands, &mut status).unwrap_or(ExitCode::FAILURE)
}
pub(crate) fn handoff(args: &[String]) -> bool {
    args.get(2).is_some_and(|arg| arg == "--handoff")
}

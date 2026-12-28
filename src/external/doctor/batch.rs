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
pub(crate) fn start(commands: &[&[String]]) -> io::Result<Child> {
    start_with(commands, &env::current_exe()?)
}
pub(crate) fn start_with(commands: &[&[String]], binary: &std::path::Path) -> io::Result<Child> {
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
        fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Another update batch is running.",
        ),
        fs::TryLockError::Error(e) => e,
    })?;
    let plan = encode(commands)?;
    let log = fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(dir.join("updates.log"))?;
    Command::new(binary)
        .arg("doctor-batch")
        .process_group(0)
        .stdin(plan)
        .stdout(log)
        .stderr(lock)
        .spawn()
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

fn update(args: &[String]) -> io::Result<()> {
    match args {
        [kind] if kind == "prune-slots" => return super::local::prune_slots(),
        [kind, clone, fingerprint] if kind == "prune" => {
            return super::local::prune(clone, fingerprint);
        }
        [kind, name, fingerprint] if kind == "retire" => {
            let paths = crate::paths::Paths::from_env().map_err(io::Error::other)?;
            return super::local::retire(&paths.orch.state("bindings"), name, fingerprint);
        }
        _ => (),
    }
    if let Some(step) = repair(args) {
        println!("{}", step.description());
        return crate::external::setup::repair(step).map_err(io::Error::other);
    }
    run_tool(args)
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
    execute(commands)
}
pub(crate) fn handoff(args: &[String]) -> bool {
    args.get(2).is_some_and(|arg| arg == "--handoff")
}

pub(crate) fn label(args: &[String]) -> String {
    if cleanup(args) && args.len() > 1 {
        format!("{} {}", args[0], args[1])
    } else {
        command(args)
    }
}

fn execute(mut commands: Vec<Vec<String>>) -> ExitCode {
    commands.sort_by_key(|args| handoff(args));
    let mut failures = vec![];
    for args in commands {
        let label = label(&args);
        println!("Running {label}");
        if let Err(error) = update(&args) {
            let message = format!("{label} failed: {error}");
            println!("{message}");
            failures.push(message.chars().take(1024).collect::<String>());
        } else {
            println!("Completed {label}");
        }
    }
    if !failures.is_empty() {
        println!("Failed fixes:\n{}", failures.join("\n"));
        return ExitCode::FAILURE;
    }
    println!("Updates finished.");
    ExitCode::SUCCESS
}

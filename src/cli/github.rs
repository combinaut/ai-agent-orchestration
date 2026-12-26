use crate::{
    domain::reviews::github::{Error, Gh, Reply, Request, Result},
    external::github::{self, Client},
};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

#[derive(clap::Subcommand)]
pub(super) enum Github {
    /// Serialize a GitHub write.
    #[command(disable_help_flag = true)]
    Write {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Read through shared GitHub admission.
    #[command(disable_help_flag = true)]
    Poll {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}
const POLL_HELP: &str = "\
usage: orch github poll [-h] ...

Read through shared GitHub admission. Use orch github write for writes.

positional arguments:
  gh          read arguments, including API GET requests and GraphQL queries

options:
  -h, --help  show this help message and exit";

pub(super) fn run(action: Github) -> ExitCode {
    match action {
        Github::Write { args } => finish(write(&args)),
        Github::Poll { args } => finish(poll(&args)),
    }
}
fn poll(args: &[String]) -> Result<u8> {
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("{POLL_HELP}");
        return Ok(0);
    }
    if args.is_empty() {
        eprintln!("{POLL_HELP}\norch github poll: missing gh arguments");
        return Ok(2);
    }
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    if !crate::domain::reviews::github::poll::read_only(&words) {
        eprintln!("{}", crate::domain::reviews::github::poll::REFUSAL);
        return Ok(2);
    }
    let reply = Client::new()?.invoke(&Request {
        args,
        input: None,
        caller: "github_poll.py",
        base: 60.,
        jitter: github::jitter(1., 5.),
        deadline: github::now().after(45.),
    })?;
    output(&reply)
}
fn output(reply: &Reply) -> Result<u8> {
    io::stdout().write_all(&reply.stdout)?;
    if !reply.stderr.is_empty() {
        eprintln!("{}", reply.stderr);
    }
    Ok(reply.code)
}
fn write_name() -> &'static str {
    super::entry::command_name("github-write", "orch github write")
}
fn finish(result: Result<u8>) -> ExitCode {
    match result {
        Ok(code) => ExitCode::from(code),
        Err(Error::Completed { source, stdout }) => {
            if let Err(error) = io::stdout().write_all(&stdout) {
                eprintln!("{error}");
            }
            finish(Err(*source))
        }
        Err(e @ Error::Usage(_)) => {
            eprintln!("{}", e.to_string().replace("github-write", write_name()));
            ExitCode::from(e.status())
        }
        Err(e) => {
            if !matches!(e, Error::Signal(_)) {
                eprintln!("{e}");
            }
            ExitCode::from(e.status())
        }
    }
}
pub(super) fn entry() -> Option<ExitCode> {
    if env::args_os().next().is_some_and(|s| {
        std::path::Path::new(&s)
            .file_name()
            .is_some_and(|n| n == "github-write")
    }) {
        return Some(match super::entry::utf8_args(1) {
            Ok(args) => finish(write(&args)),
            Err(code) => code,
        });
    }
    if env::args_os()
        .nth(1)
        .is_some_and(|a| a == "__github_supervise")
    {
        return Some(finish(github::supervise()));
    }
    None
}
fn write(mut args: &[String]) -> Result<u8> {
    let mut timeout = 300.;
    while let Some((arg, rest)) = args.split_first() {
        if matches!(arg.as_str(), "-h" | "--help") {
            print!(
                "{}",
                include_str!("github-write-help.txt").replace("github-write", write_name())
            );
            return Ok(0);
        }
        if arg == "--" {
            args = rest;
            break;
        }
        if arg == "--timeout" {
            let (value, tail) = rest
                .split_first()
                .ok_or_else(|| Error::Usage("argument --timeout: expected one argument".into()))?;
            timeout = seconds(value)?;
            args = tail;
        } else if let Some(value) = arg.strip_prefix("--timeout=") {
            timeout = seconds(value)?;
            args = rest;
        } else if arg.starts_with('-') {
            return Err(Error::Usage(format!("unrecognized arguments: {arg}")));
        } else {
            break;
        }
    }
    if args.is_empty() {
        return Err(Error::Usage(
            "pass gh arguments, for example: api -X POST repos/owner/repo/issues".into(),
        ));
    }
    let input = payload(args)?;
    output(&Client::new()?.write(args, timeout, input.as_deref())?)
}
fn seconds(raw: &str) -> Result<f64> {
    let error =
        |detail: &str| Error::Usage(format!("argument --timeout: timeout must be {detail}"));
    let value = raw.trim().parse::<f64>().map_err(|_| error("a number"))?;
    if value < 0. || !value.is_finite() {
        return Err(error("non-negative"));
    }
    if value > 600. {
        return Err(error("at most 600s"));
    }
    Ok(value)
}
fn payload(args: &[String]) -> Result<Option<Vec<u8>>> {
    use crate::domain::reviews::github::write::reads_stdin;
    use std::io::{IsTerminal, Read};
    const LIMIT: u64 = 16 * 1024 * 1024;
    if !reads_stdin(args) || io::stdin().is_terminal() {
        return Ok(None);
    }
    let mut data = Vec::new();
    if io::stdin().take(LIMIT + 1).read_to_end(&mut data)? as u64 > LIMIT {
        return Err(Error::Message("oversized GitHub input".into()));
    }
    Ok(Some(data))
}

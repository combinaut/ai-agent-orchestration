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
    /// Read through shared GitHub admission.
    #[command(disable_help_flag = true)]
    Poll {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}
pub(super) fn run(action: Github) -> ExitCode {
    match action {
        Github::Poll { args } => finish(poll(&args).and_then(|reply| output(&reply))),
    }
}
fn poll(args: &[String]) -> Result<Reply> {
    Client::new()?.invoke(&Request {
        args,
        input: None,
        caller: "github_poll.py",
        base: 60.,
        jitter: github::jitter(1., 5.),
        deadline: github::now().after(45.),
    })
}
fn output(reply: &Reply) -> Result<u8> {
    io::stdout().write_all(&reply.stdout)?;
    if !reply.stderr.is_empty() {
        eprintln!("{}", reply.stderr);
    }
    Ok(reply.code)
}
fn finish(result: Result<u8>) -> ExitCode {
    match result {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            if !matches!(e, Error::Signal(_)) {
                eprintln!("{e}");
            }
            ExitCode::from(e.status())
        }
    }
}
pub(super) fn entry() -> Option<ExitCode> {
    if env::args_os()
        .nth(1)
        .is_some_and(|a| a == "__github_supervise")
    {
        return Some(finish(github::supervise()));
    }
    None
}

use crate::{external::usage, paths::Paths};
use std::process::ExitCode;
const HELP: &str = "usage: orch-usage [--line [--color] [--icons]]";

pub(super) fn run(args: &[String]) -> ExitCode {
    if args == ["--open-popup"] {
        return super::open("usage");
    }
    if args == ["--popup"] || (args.is_empty() && super::interactive()) {
        return super::panel(crate::tui::usage::run());
    }
    let flag = |s: &str| args.iter().any(|a| a == s);
    if args.len() == 1 && (flag("-h") || flag("--help")) {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let valid = flag("--line")
        && args
            .iter()
            .all(|a| matches!(a.as_str(), "--line" | "--color" | "--icons"));
    if !args.is_empty() && !valid {
        eprintln!("{HELP} (unknown: {})", args.join(" "));
        return ExitCode::from(super::USAGE_ERROR);
    }
    let paths = match Paths::for_settings() {
        Ok(p) => p,
        Err(e) => return super::report_error(ExitCode::FAILURE, e),
    };
    if args.is_empty() {
        println!("{}", usage::report(&paths.claude));
    } else if let Some(line) = usage::line(&paths.claude, flag("--color"), flag("--icons")) {
        println!("{line}");
    }
    ExitCode::SUCCESS
}

const WATCH_COMMAND: &str = "orch watch usage";
const WATCH_ARGS: &str = "[-h] [--loop] [--interval INTERVAL]";
const WATCH_HELP: &str = "Refresh ~/.claude/coordinator/usage-cache.json on a fixed interval.

options:
  -h, --help           show this help message and exit
  --loop
  --interval INTERVAL";

#[derive(clap::Parser)]
#[command(
    no_binary_name = true,
    infer_long_args = true,
    args_override_self = true
)]
struct Options {
    #[arg(long = "loop")]
    repeat: bool,
    #[arg(long, default_value_t = 60, allow_negative_numbers = true)]
    interval: i64,
}

fn invalid(reason: &str) -> ExitCode {
    eprintln!("usage: {WATCH_COMMAND} {WATCH_ARGS}\n{WATCH_COMMAND}: error: {reason}");
    ExitCode::from(super::USAGE_ERROR)
}

fn diagnostic(e: &clap::Error, args: &[String]) -> ExitCode {
    use clap::error::{ContextKind, ErrorKind};
    if e.kind() == ErrorKind::DisplayHelp {
        println!("usage: {WATCH_COMMAND} {WATCH_ARGS}\n\n{WATCH_HELP}");
        return ExitCode::SUCCESS;
    }
    if let Some(v) = e.get(ContextKind::InvalidValue) {
        if v.to_string().is_empty() && args.last().is_some_and(|s| s == "--interval") {
            return invalid("argument --interval: expected one argument");
        }
        return invalid(&format!("argument --interval: invalid int value: '{v}'"));
    }
    if e.get(ContextKind::InvalidArg)
        .is_some_and(|a| a.to_string().starts_with("--interval "))
    {
        return invalid("argument --interval: expected one argument");
    }
    invalid(&format!("unrecognized arguments: {}", args.join(" ")))
}

pub(super) fn watch(args: &[String]) -> ExitCode {
    use clap::Parser;
    let options = match Options::try_parse_from(args) {
        Ok(v) => v,
        Err(e) => return diagnostic(&e, args),
    };
    if options.interval < 5 {
        return invalid("interval must be >= 5");
    }
    let seconds = options.interval.unsigned_abs();
    match usage::watch(options.repeat, std::time::Duration::from_secs(seconds)) {
        Ok(code) => ExitCode::from(code),
        Err(e) => super::report_error(ExitCode::from(super::CANNOT_CREATE), e),
    }
}

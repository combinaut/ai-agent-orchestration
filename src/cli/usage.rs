use crate::{external::usage, paths::Paths};
use std::process::ExitCode;
const HELP: &str = "[--line [--color] [--icons] | --popup | --open-popup]

  --line        Print a compact usage line.
  --color       Color the usage line.
  --icons       Add icons to the usage line.
  --popup       Open usage on this terminal.
  --open-popup  Open usage in Herdr.
  -h, --help    Print help.";

pub(super) fn run(args: &[String]) -> ExitCode {
    if args == ["--open-popup"] {
        return super::open("usage");
    }
    if args == ["--popup"] || (args.is_empty() && super::interactive()) {
        return super::panel(crate::tui::usage::run());
    }
    let name = super::entry::command_name("orch-usage", "orch usage");
    let flag = |s: &str| args.iter().any(|a| a == s);
    if args.len() == 1 && (flag("-h") || flag("--help")) {
        println!("usage: {name} {HELP}");
        return ExitCode::SUCCESS;
    }
    let valid = flag("--line")
        && args
            .iter()
            .all(|a| matches!(a.as_str(), "--line" | "--color" | "--icons"));
    if !args.is_empty() && !valid {
        eprintln!("usage: {name} {HELP} (unknown: {})", args.join(" "));
        return ExitCode::from(super::USAGE_ERROR);
    }
    let paths = match Paths::for_settings() {
        Ok(p) => p,
        Err(e) => return super::report_error(ExitCode::FAILURE, e),
    };
    if args.is_empty() {
        println!("{}", usage::report(&paths.claude));
    } else if let Some(line) = usage::line(&paths, flag("--color"), flag("--icons")) {
        println!("{line}");
    }
    ExitCode::SUCCESS
}

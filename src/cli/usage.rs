use crate::{external::usage, paths::Paths};
use std::process::ExitCode;
const HELP: &str = "usage: orch-usage [--line [--color] [--icons] | --popup | --open-popup]";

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
    } else if let Some(line) = usage::line(&paths, flag("--color"), flag("--icons")) {
        println!("{line}");
    }
    ExitCode::SUCCESS
}

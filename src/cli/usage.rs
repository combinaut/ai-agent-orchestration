use crate::{external::usage, paths::Paths};
use std::process::ExitCode;
const HELP: &str = "usage: orch-usage [--line [--color] [--icons]]";

pub(super) fn run(args: &[String]) -> ExitCode {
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
        return ExitCode::from(2);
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
pub(super) fn watch(repeat: bool, interval: i64) -> ExitCode {
    if interval < 5 {
        eprintln!(
            "usage: usage_watch.py [-h] [--loop] [--interval INTERVAL]\nusage_watch.py: error: interval must be >= 5"
        );
        return ExitCode::from(2);
    }
    let seconds = u64::try_from(interval).unwrap_or(60);
    match usage::watch(repeat, std::time::Duration::from_secs(seconds)) {
        Ok(code) => ExitCode::from(code),
        Err(e) => super::report_error(ExitCode::from(73), e),
    }
}

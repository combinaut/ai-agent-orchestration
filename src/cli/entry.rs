use super::{ExitCode, agy, ask, github, usage};
/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    if let Some(status) = agy::entry() {
        return status;
    }
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_default();
    let name = std::path::Path::new(&program).file_name();
    if let Some(code) = alias(name.and_then(|s| s.to_str())) {
        return code;
    }
    if let Some(status) = internal(args) {
        return status;
    }
    if name.is_some_and(|n| n == "heavy-slot") {
        return super::slot_status(std::env::args_os().skip(1).collect());
    }
    if let Some(status) = github::entry() {
        return status;
    }
    if name.is_some_and(|n| n == "ask-user-question") {
        return ask(&std::env::args().skip(1).collect::<Vec<_>>());
    }
    if collector() {
        return usage::watch(&std::env::args().skip(3).collect::<Vec<_>>());
    }
    if name.is_some_and(|n| n == "orch-sweep-record") {
        return record_alias();
    }
    dispatch(std::env::args_os())
}

fn internal(mut args: std::env::ArgsOs) -> Option<ExitCode> {
    match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("__slot-exec") => Some(ExitCode::from(crate::external::machine::exec_job(
            &args.collect::<Vec<_>>(),
        ))),
        Some(crate::external::usage::statusline::COMMAND) => Some(
            crate::external::usage::statusline::run().map_or(ExitCode::FAILURE, ExitCode::from),
        ),
        _ => None,
    }
}

pub(crate) fn dispatch(args: impl IntoIterator<Item = std::ffi::OsString>) -> ExitCode {
    use clap::Parser;
    match super::Cli::try_parse_from(args) {
        Ok(cli) => super::execute(cli.command),
        Err(error) => super::parse_error(&error),
    }
}

fn collector() -> bool {
    let mut args = std::env::args_os().skip(1);
    args.by_ref().take(2).eq(["watch", "usage"])
        && !args.any(|arg| {
            arg.to_str().is_some_and(|s| {
                matches!(
                    s.split('=').next(),
                    Some("--once" | "--state-dir" | "--scope" | "--scan")
                )
            })
        })
}

fn record_alias() -> ExitCode {
    use clap::Parser;
    let args = ["orch", "sweep", "record"]
        .map(std::ffi::OsString::from)
        .into_iter()
        .chain(std::env::args_os().skip(1));
    match super::Cli::try_parse_from(args) {
        Ok(cli) => super::execute(cli.command),
        Err(error) if error.use_stderr() => super::sweep::failure(&error.to_string()),
        Err(error) => super::parse_error(&error),
    }
}

fn alias(name: Option<&str>) -> Option<ExitCode> {
    use clap::Parser;
    let prefix: &[&str] = match name? {
        "orch-agents" => return Some(super::agents::run()),
        "orch-settings" => {
            return Some(super::settings::run(
                &std::env::args().skip(1).collect::<Vec<_>>(),
            ));
        }
        "orch-signal" => &["orch", "signal"],
        "orch-usage" => return Some(usage::run(&std::env::args().skip(1).collect::<Vec<_>>())),
        "orch-pane-title" => &["orch", "pane", "title"],
        "orch-gate" => &["orch", "gate"],
        "orch-doctor" => &["orch", "doctor"],
        "orch-sweep" => &["orch", "sweep"],
        _ => return None,
    };
    let args = prefix
        .iter()
        .map(std::ffi::OsString::from)
        .chain(std::env::args_os().skip(1));
    Some(match super::Cli::try_parse_from(args) {
        Ok(cli) => super::execute(cli.command),
        Err(e) => super::parse_error(&e),
    })
}

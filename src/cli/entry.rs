use super::{ExitCode, agy, ask, dispatch, github, usage};
/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    if let Some(status) = agy::entry() {
        return status;
    }
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_default();
    let name = std::path::Path::new(&program).file_name();
    match name.and_then(|n| n.to_str()) {
        Some("orch-agents") => return super::agents::run(),
        Some("orch-settings") => {
            return super::settings::run(&std::env::args().skip(1).collect::<Vec<_>>());
        }
        _ => {}
    }
    if name.is_some_and(|n| n == "orch-signal") {
        use clap::Parser;
        let prefix = ["orch", "signal"].map(std::ffi::OsString::from);
        return match super::Cli::try_parse_from(prefix.into_iter().chain(args)) {
            Ok(cli) => super::execute(cli.command),
            Err(error) => super::parse_error(&error),
        };
    }
    if args.next().is_some_and(|arg| arg == "__slot-exec") {
        return ExitCode::from(crate::external::machine::exec_job(
            &args.collect::<Vec<_>>(),
        ));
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
    if std::env::args_os().next().is_some_and(|p| {
        std::path::Path::new(&p)
            .file_name()
            .is_some_and(|n| n == "orch-sweep-record")
    }) {
        return record_alias();
    }
    dispatch()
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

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
        return with_utf8_args(1, ask);
    }
    dispatch(std::env::args_os())
}

pub(super) fn command_name(alias: &'static str, command: &'static str) -> &'static str {
    let program = std::env::args_os().next().unwrap_or_default();
    if std::path::Path::new(&program)
        .file_name()
        .is_some_and(|name| name == alias)
        || std::env::args_os().nth(1).is_some_and(|name| name == alias)
    {
        return alias;
    }
    command
}

pub(super) fn utf8_args(skip: usize) -> Result<Vec<String>, ExitCode> {
    std::env::args_os()
        .skip(skip)
        .map(|arg| {
            arg.into_string().map_err(|_| {
                super::report_error(
                    ExitCode::from(super::USAGE_ERROR),
                    "arguments must be UTF-8",
                )
            })
        })
        .collect()
}

fn with_utf8_args(skip: usize, f: fn(&[String]) -> ExitCode) -> ExitCode {
    match utf8_args(skip) {
        Ok(args) => f(&args),
        Err(code) => code,
    }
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

fn alias(name: Option<&str>) -> Option<ExitCode> {
    use clap::Parser;
    let name = name?;
    let prefix: &[&str] = match name {
        "orch-agents" => &["orch", "agents"],
        "orch-settings" => return Some(with_utf8_args(1, super::settings::run)),
        "orch-signal" => &["orch", "signal"],
        "orch-usage" => return Some(with_utf8_args(1, usage::run)),
        "orch-pane-title" => &["orch", "pane", "title"],
        "orch-gate" => &["orch", "gate"],
        "orch-doctor" => &["orch", "doctor"],
        "orch-sweep" => &["orch", "sweep"],
        "orch-sweep-record" => &["orch", "sweep", "record"],
        _ => return None,
    };
    let args = prefix
        .iter()
        .map(std::ffi::OsString::from)
        .chain(std::env::args_os().skip(1));
    Some(match super::Cli::try_parse_from(args) {
        Ok(cli) => super::execute(cli.command),
        Err(e) => alias_error(&e, name, prefix),
    })
}

fn alias_error(error: &clap::Error, name: &str, prefix: &[&str]) -> ExitCode {
    let text = error.to_string().replace(&prefix.join(" "), name);
    if error.use_stderr() && name == "orch-sweep-record" {
        return super::sweep::failure(&text);
    }
    if error.use_stderr() && name == "orch-sweep" {
        return super::output::sweep_error(&text);
    }
    if error.use_stderr() {
        eprint!("{text}");
    } else {
        print!("{text}");
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
}

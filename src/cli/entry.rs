use super::{ExitCode, agy, ask, dispatch, github, usage};
/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "__slot-exec") {
        return ExitCode::from(crate::external::machine::exec_job(
            &args.collect::<Vec<_>>(),
        ));
    }
    let program = std::env::args_os().next().unwrap_or_default();
    match std::path::Path::new(&program)
        .file_name()
        .and_then(|s| s.to_str())
    {
        Some("orch-agents") => return super::agents::run(),
        Some("orch-settings") => {
            return super::settings::run(&std::env::args().skip(1).collect::<Vec<_>>());
        }
        _ => {}
    }
    if let Some(status) = agy::entry() {
        return status;
    }
    if let Some(status) = github::entry() {
        return status;
    }
    if std::env::args_os().next().is_some_and(|p| {
        std::path::Path::new(&p)
            .file_name()
            .is_some_and(|n| n == "ask-user-question")
    }) {
        return ask(&std::env::args().skip(1).collect::<Vec<_>>());
    }
    if collector() {
        return usage::watch(&std::env::args().skip(3).collect::<Vec<_>>());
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

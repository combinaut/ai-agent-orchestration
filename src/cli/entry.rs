use super::{ExitCode, agy, ask, dispatch, github, usage};
/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == "__slot-exec") {
        return ExitCode::from(crate::external::machine::exec_job(
            &args.collect::<Vec<_>>(),
        ));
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
    if std::env::args_os().skip(1).take(2).eq(["watch", "usage"]) {
        return usage::watch(&std::env::args().skip(3).collect::<Vec<_>>());
    }
    dispatch()
}

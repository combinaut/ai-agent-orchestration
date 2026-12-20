use clap::Command;

/// Parses the process arguments and handles help, version and usage errors.
pub fn run() {
    Command::new(env!("CARGO_PKG_NAME"))
        .version(env!("CARGO_PKG_VERSION"))
        .about(env!("CARGO_PKG_DESCRIPTION"))
        .arg_required_else_help(true)
        .get_matches();
}

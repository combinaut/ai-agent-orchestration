mod sidebar;
mod statusline;
mod gate;
mod github;
mod open_work;
mod pane;
mod watch;
mod pr_tabs;
mod reviews;
mod sweep;
mod worker;
mod todo;
use std::fmt::Display;
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};

mod doctor;
mod legacy;
mod setup;

#[derive(Parser)]
#[command(version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Control the Herdr Agents panel.
    Sidebar { action: sidebar::Action },
    /// Render Claude prompt metadata from stdin.
    Statusline,
    /// Open, hide or close a user question.
    #[command(disable_help_flag = true)]
    Ask {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Respond to the current Herdr quota alert.
    Quota {
        /// Display the alert on this terminal.
        #[arg(long)]
        popup: bool,
    },
    /// Open AI usage or print weekly usage and closed session costs.
    #[command(disable_help_flag = true)]
    Usage {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    #[command(flatten)]
    Todo(todo::Command),
    #[command(hide = true)]
    DoctorBatch,
    #[command(hide = true)]
    QuestionFinish {
        path: std::path::PathBuf,
        digest: String,
        when: Option<jiff::Timestamp>,
    },
    /// Inspect the installation and suggest fixes.
    Doctor(doctor::Args),
    /// Map legacy files or scan a pull request.
    Legacy {
        #[command(subcommand)]
        action: legacy::Action,
    },
    /// Install, update, repair or preview the kit.
    Setup(setup::Setup),
    /// Open an interactive terminal popup.
    Popup {
        #[command(subcommand)]
        page: Popup,
    },
    /// Run a background watcher.
    Watch(watch::Options),
    Reviews(reviews::Reviews),
    #[command(subcommand)]
    Gate(gate::Gate),
    #[command(subcommand)]
    Sweep(sweep::Sweep),
    /// Inspect open workspaces and repositories.
    #[command(subcommand)]
    OpenWork(open_work::Action),
    /// Coordinate GitHub CLI requests.
    #[command(subcommand)]
    Github(github::Github),
    /// Serve Chrome PR tabs.
    #[command(subcommand)]
    PrTabs(pr_tabs::Action),
    /// Manage panes.
    #[command(subcommand)]
    Pane(pane::Pane),
    /// Manage workers.
    #[command(subcommand)]
    Worker(worker::Worker),
    /// Publish or answer worker signals.
    #[command(subcommand)]
    Signal(signal::Signal),
    /// Print the resolved global settings.
    #[command(disable_help_flag = true)]
    Settings {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        files: Vec<String>,
    },
}

#[derive(Subcommand)]
enum Popup {
    /// Answer a Markdown question.
    Questions { path: std::path::PathBuf },
    /// Edit global settings.
    Settings,
}

mod agy;
mod settings;
mod signal;
mod usage;

/// Parses arguments and returns the command's exit status.
pub fn run() -> ExitCode {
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
fn dispatch() -> ExitCode {
    let command = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(error) => return parse_error(&error),
    };
    execute(command)
}
fn execute(command: Command) -> ExitCode {
    match command {
        Command::Sidebar { action } => sidebar::run(action),
        Command::Statusline => statusline::run(),
        Command::Reviews(args) => reviews::run(&args),
        Command::Gate(action) => gate::run(&action),
        Command::Sweep(action) => sweep::run(&action),
        Command::PrTabs(action) => pr_tabs::run(&action),
        Command::Ask { args } => ask(&args),
        Command::QuestionFinish { path, digest, when } => {
            crate::external::questions::finish(&path, &digest, when)
        }
        Command::Popup {
            page: Popup::Questions { path },
        } => crate::tui::questions::run(&path),
        Command::Quota { .. } => panel(crate::tui::quota::run()),
        Command::Todo(command) => command.run().unwrap_or_else(|error| todo::report(&error)),
        Command::DoctorBatch => crate::external::doctor::batch::run(),
        Command::Doctor(args) => args.run(),
        Command::Legacy { action } => action.run(),
        Command::Popup {
            page: Popup::Settings,
        } => popup(),
        Command::Watch(options) => watch::run(&options),
        Command::OpenWork(action) => open_work::run(action),
        Command::Github(action) => github::run(action),
        Command::Pane(action) => status("orch pane", pane::run(&action)),
        Command::Signal(action) => status("orch-signal", signal::run(action)),
        Command::Worker(action) => status(&action.label(), worker::run(&action)),
        Command::Usage { args } => trailing(&args, usage::run),
        Command::Settings { files } => {
            if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
                return settings::run(&std::env::args().skip(2).collect::<Vec<_>>());
            }
            settings::run(&files)
        }
        Command::Setup(command) => command
            .run()
            .unwrap_or_else(|error| report_error(ExitCode::FAILURE, error)),
    }
}

fn status(name: &str, result: crate::domain::agents::Result<()>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name}: {e}");
            ExitCode::from(e.status())
        }
    }
}
fn trailing(args: &[String], run: fn(&[String]) -> ExitCode) -> ExitCode {
    // Clap consumes a leading separator even for trailing arguments.
    if std::env::args_os().nth(2).is_some_and(|arg| arg == "--") {
        return run(&std::env::args().skip(2).collect::<Vec<_>>());
    }
    run(args)
}

fn report_error(code: ExitCode, error: impl Display) -> ExitCode {
    eprintln!("orch: {error}");
    code
}

fn popup() -> ExitCode {
    match crate::external::settings::popup::FileStore::open() {
        Ok((store, draft)) => crate::tui::settings::run(Box::new(store), draft),
        Err(error) => report_error(ExitCode::from(crate::SettingsError::STATUS), error),
    }
}
fn ask(args: &[String]) -> ExitCode {
    match crate::external::questions::ask(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(err.status())
        }
    }
}
fn panel(result: std::io::Result<ExitCode>) -> ExitCode {
    result.unwrap_or_else(|e| report_error(ExitCode::FAILURE, e))
}
fn open(name: &str) -> ExitCode {
    panel(crate::external::popup::open(name).map(|()| ExitCode::SUCCESS))
}
fn interactive() -> bool {
    use std::io::{self, IsTerminal};
    io::stdin().is_terminal() && io::stdout().is_terminal()
}
fn one_line(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}
fn parse_error(error: &clap::Error) -> ExitCode {
    if error.use_stderr()
        && Cli::command()
            .ignore_errors(true)
            .try_get_matches()
            .is_ok_and(|m| m.subcommand_name() == Some("sweep"))
    {
        let usage = error
            .to_string()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        return report_error(ExitCode::FAILURE, one_line(&usage));
    }
    if let Err(source) = error.print() {
        return report_error(ExitCode::FAILURE, source);
    }
    ExitCode::from(u8::try_from(error.exit_code()).unwrap_or(1))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_keeps_command_status() {
        let status = report_error(ExitCode::from(73), "cannot create file");
        assert_eq!(status, ExitCode::from(73));
    }
}

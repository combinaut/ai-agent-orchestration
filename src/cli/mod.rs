mod agents;
mod slot;
use std::ffi::OsString;
mod gate;
mod github;
mod open_work;
mod pane;
mod pr_tabs;
mod reviews;
mod sidebar;
mod statusline;
mod sweep;
mod todo;
mod watch;
mod worker;
use clap::{CommandFactory, Parser, Subcommand};
use std::fmt::Display;
use std::process::ExitCode;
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
    /// List agents with workspace owners and roles.
    Agents,
    /// Shares the machine's places for heavy jobs
    #[command(disable_help_flag = true)]
    Slot {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Control the Herdr Agents panel.
    Sidebar {
        action: sidebar::Action,
    },
    /// Render Claude prompt metadata from stdin.
    Statusline,
    /// Open, hide or close a user question.
    #[command(disable_help_flag = true)]
    #[command(alias = "ask-user-question")]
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
mod entry;
mod settings;
mod signal;
mod usage;
pub use entry::run;
fn dispatch() -> ExitCode {
    let command = match Cli::try_parse() {
        Ok(cli) => cli.command,
        Err(error) => return parse_error(&error),
    };
    execute(command)
}
fn execute(command: Command) -> ExitCode {
    match command {
        Command::Agents => agents::run(),
        Command::Slot { args } => slot_status(args),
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
        Command::Popup { page } => page.run(),
        Command::Quota { .. } => panel(crate::tui::quota::run()),
        Command::Todo(command) => command.run().unwrap_or_else(|error| todo::report(&error)),
        Command::DoctorBatch => crate::external::doctor::batch::run(),
        Command::Doctor(args) => args.run(),
        Command::Legacy { action } => action.run(),
        Command::Watch(options) => watch::run(&options),
        Command::OpenWork(action) => open_work::run(action),
        Command::Github(action) => github::run(action),
        Command::Pane(action) => status("orch pane", pane::run(&action)),
        Command::Signal(action) => status("orch-signal", signal::run(action)),
        Command::Worker(action) => status(&action.label(), worker::run(&action)),
        Command::Usage { args } => trailing(&args, usage::run),
        Command::Settings { files } => trailing(&files, settings::run),
        Command::Setup(command) => command
            .run()
            .unwrap_or_else(|error| report_error(ExitCode::FAILURE, error)),
    }
}
fn slot_status(args: Vec<OsString>) -> ExitCode {
    match slot::run(args) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(error.exit_code())
        }
    }
}
impl Popup {
    fn run(self) -> ExitCode {
        match self {
            Self::Questions { path } => crate::tui::questions::run(&path),
            Self::Settings => popup(),
        }
    }
}
mod output;
use output::{
    ask, interactive, one_line, open, panel, parse_error, popup, report_error, status, trailing,
};
